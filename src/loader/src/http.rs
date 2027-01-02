use std::{
    collections::BTreeMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

use injector::http::{MAX_RESPONSE_BODY, Request, Response};
use ureq::http::{self, Uri};

use crate::whitelist::Whitelist;

const MAX_REDIRECTS: usize = 5;
const FORBIDDEN_HEADERS: [&str; 7] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "upgrade",
    "te",
    "trailer",
];
const PRIVATE_HEADERS: [&str; 3] = ["authorization", "cookie", "proxy-authorization"];

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .user_agent(crate::paths::USER_AGENT)
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into()
});

pub fn user_agent_builder(
    timeout: Duration,
) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(crate::paths::USER_AGENT)
}

pub fn host_of(uri: &Uri) -> Result<String, String> {
    if !matches!(uri.scheme_str(), Some("http" | "https")) {
        return Err(format!("{uri} isn't an http or https URL"));
    }
    let host = uri.host().ok_or_else(|| format!("{uri} has no host"))?;
    Ok(host.trim_end_matches('.').to_ascii_lowercase())
}

fn checked_host(allowed: &Whitelist, uri: &Uri) -> Result<String, String> {
    let host = host_of(uri)?;
    if allowed.allows(&host) {
        Ok(host)
    } else {
        Err(format!(
            "{host} isn't on the HTTP whitelist; add it under Settings in the loader"
        ))
    }
}

fn resolve(from: &Uri, location: &str) -> Result<Uri, String> {
    let bad = |why: &dyn std::fmt::Display| format!("bad redirect to \"{location}\": {why}");
    let target: Uri = location.parse().map_err(|e| bad(&e))?;
    if target.scheme().is_some() {
        return Ok(target);
    }
    let (scheme, authority) = (
        from.scheme_str().unwrap_or("https"),
        from.authority().ok_or_else(|| bad(&"no host"))?,
    );
    let path = if location.starts_with('/') {
        location.to_owned()
    } else {
        let base = from.path();
        format!("{}{location}", &base[..=base.rfind('/').unwrap_or(0)])
    };
    format!("{scheme}://{authority}{path}")
        .parse()
        .map_err(|e| bad(&e))
}

fn run(
    request: http::Request<()>,
    body: Option<&str>,
    timeout: Duration,
) -> Result<http::Response<ureq::Body>, String> {
    fn timed<S: ureq::AsSendBody>(
        request: http::Request<S>,
        timeout: Duration,
    ) -> Result<http::Response<ureq::Body>, ureq::Error> {
        let configured = AGENT.configure_request(request);
        AGENT.run(configured.timeout_global(Some(timeout)).build())
    }
    match body {
        Some(body) => timed(request.map(|()| body.as_bytes().to_vec()), timeout),
        None => timed(request, timeout),
    }
    .map_err(|e| e.to_string())
}

pub fn perform(allowed: &Whitelist, request: &Request) -> Result<Response, String> {
    request.validate()?;
    let started = Instant::now();
    let total = Duration::from_millis(request.timeout_ms);
    let mut uri: Uri = request
        .url
        .trim()
        .parse()
        .map_err(|e| format!("\"{}\" isn't a URL: {e}", request.url))?;
    let first_host = host_of(&uri)?;
    let first_https = uri.scheme_str() == Some("https");
    let mut method = request.method.to_ascii_uppercase();
    let mut body = request.body.as_deref();
    let mut headers = Vec::new();
    for (name, value) in &request.headers {
        let lower = name.to_ascii_lowercase();
        if FORBIDDEN_HEADERS.contains(&lower.as_str())
            || lower.starts_with("proxy-") && lower != "proxy-authorization"
        {
            return Err(format!("http_request: the {name} header can't be set"));
        }
        let private = PRIVATE_HEADERS.contains(&lower.as_str());
        headers.push((name.as_str(), value.as_str(), private));
    }

    for _ in 0..=MAX_REDIRECTS {
        let host = checked_host(allowed, &uri)?;
        let left = total
            .checked_sub(started.elapsed())
            .filter(|left| !left.is_zero())
            .ok_or("the request timed out")?;
        let same_host = host == first_host && (!first_https || uri.scheme_str() == Some("https"));
        let mut builder = http::Request::builder()
            .method(method.as_str())
            .uri(uri.clone());
        for &(name, value, private) in &headers {
            if same_host || !private {
                builder = builder.header(name, value);
            }
        }
        let built = builder.body(()).map_err(|e| format!("http_request: {e}"))?;
        let mut response = run(built, body, left)?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get(http::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        if let Some(location) = location.filter(|_| matches!(status, 301..=303 | 307 | 308)) {
            uri = resolve(&uri, &location)?;
            if matches!(status, 301..=303) && method != "GET" && method != "HEAD" {
                method = "GET".into();
                body = None;
            }
            continue;
        }

        let mut out = BTreeMap::new();
        for (name, value) in response.headers() {
            let value = String::from_utf8_lossy(value.as_bytes());
            out.entry(name.as_str().to_owned())
                .and_modify(|have: &mut String| {
                    have.push_str(", ");
                    have.push_str(&value);
                })
                .or_insert_with(|| value.into_owned());
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_RESPONSE_BODY as u64)
            .read_to_vec()
            .map_err(|e| format!("couldn't read the response: {e}"))?;
        return Ok(Response {
            status,
            headers: out,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        });
    }
    Err(format!("more than {MAX_REDIRECTS} redirects"))
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        sync::mpsc,
        thread,
    };

    use super::*;
    use crate::api::Config;

    fn allowed() -> Whitelist {
        let config = Config {
            api_url: "http://127.0.0.1".into(),
            supabase_url: String::new(),
            anon_key: String::new(),
            site_url: String::new(),
            prices_url: String::new(),
        };
        Whitelist::new(Vec::new(), &config)
    }

    fn request(url: String, timeout_ms: u64) -> Request {
        serde_json::from_value(serde_json::json!({ "url": url, "timeout": timeout_ms })).unwrap()
    }

    #[test]
    fn requests_share_a_connection_but_each_keeps_its_own_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (done, wait) = mpsc::channel::<()>();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let mut next = || lines.by_ref().map_while(Result::ok).find(String::is_empty);
            for _ in 0..2 {
                next().expect("both requests come on one connection");
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                    .unwrap();
            }
            next().expect("the third request comes on it too");
            wait.recv().ok();
        });
        for _ in 0..2 {
            let answer = perform(&allowed(), &request(url.clone(), 5_000)).unwrap();
            assert_eq!(answer.body, "ok");
        }
        let started = Instant::now();
        assert!(perform(&allowed(), &request(url, 200)).is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
        done.send(()).unwrap();
        server.join().unwrap();
    }
}
