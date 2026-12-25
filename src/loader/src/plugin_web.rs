use std::{
    collections::HashMap,
    sync::{Arc, PoisonError, RwLock, Weak},
    thread,
    time::Duration,
};

use injector::http::{Request, Response};

use loader::backend::{self, Settings, Target};

use crate::whitelist::Whitelist;

const POLL_EVERY: Duration = Duration::from_millis(700);
const USER_AGENT: &str = "game-plugin/1.0";

#[derive(Default)]
pub struct PluginWeb {
    clients: HashMap<u32, Arc<()>>,
}

fn anonymous(mut request: Request) -> Request {
    let named = |name: &String| name.eq_ignore_ascii_case("user-agent");
    if !request.headers.keys().any(named) {
        request
            .headers
            .insert("user-agent".into(), USER_AGENT.into());
    }
    request
}

fn perform(whitelist: &RwLock<Whitelist>, request: Request) -> Result<Response, String> {
    let allowed = whitelist
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    allowed.perform(&anonymous(request))
}

fn serve(target: &Target, settings: &Settings, whitelist: &RwLock<Whitelist>, followed: &Weak<()>) {
    let mut answered = None;
    while followed.strong_count() > 0 {
        if let Ok(Some(asked)) = backend::plugin_request(target, settings)
            && answered != Some(asked.id)
        {
            let answer = perform(whitelist, asked.request);
            if backend::plugin_answer(target, settings, asked.id, &answer).is_ok() {
                answered = Some(asked.id);
            }
        }
        thread::sleep(POLL_EVERY);
    }
}

impl PluginWeb {
    pub fn follow(
        &mut self,
        targets: &[Target],
        settings: &Settings,
        whitelist: &Arc<RwLock<Whitelist>>,
    ) {
        let loaded = || targets.iter().filter(|t| t.client.loaded.is_some());
        self.clients
            .retain(|pid, _| loaded().any(|target| target.client.pid == *pid));
        for target in loaded() {
            self.clients.entry(target.client.pid).or_insert_with(|| {
                let following = Arc::new(());
                let followed = Arc::downgrade(&following);
                let (target, settings) = (target.clone(), settings.clone());
                let whitelist = whitelist.clone();
                thread::spawn(move || serve(&target, &settings, &whitelist, &followed));
                following
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    use super::*;

    fn sent(headers: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let site = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes = [0; 2048];
            let read = stream.read(&mut bytes).unwrap();
            let reply = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]";
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&bytes[..read]).to_lowercase()
        });
        let request = format!(r#"{{"url":"http://127.0.0.1:{port}/list","headers":{headers}}}"#);
        let request = injector::http::parse_request(&request).unwrap();
        let url = || "https://example.com".to_owned();
        let config = crate::api::Config {
            api_url: url(),
            supabase_url: url(),
            anon_key: String::new(),
            site_url: url(),
            prices_url: url(),
        };
        let whitelist = RwLock::new(Whitelist::new(vec!["127.0.0.1".into()], &config));
        assert_eq!(perform(&whitelist, request).unwrap().body, "[]");
        site.join().unwrap()
    }

    #[test]
    fn a_site_never_learns_of_the_loader() {
        let plain = sent("{}");
        assert!(plain.contains(&format!("user-agent: {USER_AGENT}")));
        assert!(!plain.contains("volcren"));
        let own = sent(r#"{"User-Agent":"mine"}"#);
        assert!(own.contains("user-agent: mine"));
        assert_eq!(own.matches("user-agent").count(), 1);
    }
}
