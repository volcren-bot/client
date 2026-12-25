use std::{fs, path::PathBuf};

use serde_json::json;

use crate::{
    api::{Api, ApiError, Config, Stats, StoreScript, models::Quote},
    fake_api::{FakeServer, Reply, Request},
    injectors::Pinned,
    session::{self, Prepared, asks_first, restart_listing, revision_dir, sha256_hex, start_block},
};

const SCRIPT_ID: &str = "7d081fdd-59de-4a4e-9c29-b2f92d9bc697";
const COMMUNITY_ID: &str = "0f3c1b52-8f0e-4c3a-9a58-1d6a4f7b2e90";
const MAIN: &str = "print('main')";
const UTIL: &str = "return 1";

#[derive(Clone, Copy)]
struct Server {
    revision: i64,
    start_status: u16,
    file_status: u16,
    wrong_checksum: bool,
    entry: &'static str,
    price: i64,
    encrypted: bool,
    role: &'static str,
    microcredits: i64,
    quoted_injector: Option<&'static str>,
    session_injector: &'static str,
}

const KEY_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

fn seal(revision: i64, name: &str, plain: &str) -> Vec<u8> {
    use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
    let key: Vec<u8> = (0..32).collect();
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &key).unwrap());
    let nonce = [7u8; 12];
    let mut body = plain.as_bytes().to_vec();
    let aad = format!("volcren:{SCRIPT_ID}/{revision:09}/{name}");
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(aad.as_bytes()),
        &mut body,
    )
    .unwrap();
    [nonce.to_vec(), body].concat()
}

impl Server {
    const fn healthy() -> Self {
        Self {
            revision: 4,
            start_status: 200,
            file_status: 200,
            wrong_checksum: false,
            entry: "main.luau",
            price: 180_000,
            encrypted: false,
            role: "user",
            microcredits: 0,
            quoted_injector: Some(crate::update::VERSION),
            session_injector: crate::update::VERSION,
        }
    }

    fn start(self) -> FakeServer {
        FakeServer::start(move |base, request| self.answer(base, request))
    }

    fn answer(&self, base: &str, request: &Request) -> Reply {
        let path = request.path.split('?').next().unwrap_or("");
        match (request.method.as_str(), path) {
            ("GET", "/launcher/me") => Reply::json(
                200,
                json!({ "username": "tester", "role": self.role, "microcredits": self.microcredits, "min_balance_minutes": 10, "api_version": 3 }),
            ),
            ("GET", "/launcher/scripts")
                if request.path.contains("community=true") && self.role == "user" =>
            {
                Reply::json(
                    403,
                    json!({ "error": "Only testers can browse community scripts." }),
                )
            }
            ("GET", "/launcher/scripts") => {
                let only_community = request.path.contains("community=true");
                let scripts = [
                    json!({ "id": SCRIPT_ID, "url": "tempoross", "title": "Tempoross", "price": 180_000, "revision": 4, "can_access": true }),
                    json!({ "id": COMMUNITY_ID, "url": "mine", "title": "Mine", "price": 0, "revision": 4, "can_access": true, "community": true, "granted": true }),
                ];
                let scripts: Vec<_> = scripts
                    .into_iter()
                    .filter(|s| !only_community || s["community"] == true)
                    .collect();
                Reply::json(200, json!({ "scripts": scripts }))
            }
            ("GET", p) if p.starts_with("/launcher/scripts/") && p.ends_with("/manifest") => {
                Reply::json(
                    200,
                    json!({ "revision": 4, "manifest": { "settings": { "fields": [] } } }),
                )
            }
            ("GET", p) if p.starts_with("/launcher/scripts/") && p.ends_with("/quote") => {
                Reply::json(
                    200,
                    json!({ "price": 180_000, "rank": 0, "fee": 0, "required": 30_000, "injector": self.quoted_injector }),
                )
            }
            ("POST", "/launcher/scripts/redeem") => match request.json()["code"]
                .as_str()
                .and_then(|code| code.chars().next())
            {
                Some('a') => Reply::json(200, json!({ "script_id": COMMUNITY_ID, "url": "mine" })),
                Some('b') => Reply::json(
                    409,
                    json!({ "error": "This share code has already been used.", "reason": "used" }),
                ),
                Some('c') => Reply::json(
                    410,
                    json!({ "error": "This share code has expired.", "reason": "expired" }),
                ),
                Some('d') => Reply::json(
                    429,
                    json!({ "error": "Too many failed attempts. Try again later.", "reason": "rate_limited" }),
                ),
                _ => Reply::json(
                    404,
                    json!({ "error": "This share code is not valid.", "reason": "invalid" }),
                ),
            },
            ("DELETE", p) if p == format!("/launcher/scripts/{COMMUNITY_ID}/grant") => {
                Reply::json(200, json!({ "removed": true }))
            }
            ("DELETE", p) if p.starts_with("/launcher/scripts/") => Reply::json(
                404,
                json!({ "error": "This script isn't granted to your account." }),
            ),
            ("POST", "/launcher/sessions") if self.start_status == 402 => Reply::json(
                402,
                json!({ "error": "Not enough credits.", "required": 30_000 }),
            ),
            ("POST", "/launcher/sessions") => {
                let checksum = |name: &str, text: &str| {
                    if self.wrong_checksum {
                        "0".repeat(64)
                    } else if self.encrypted {
                        sha256_hex(&seal(self.revision, name, text))
                    } else {
                        sha256_hex(text.as_bytes())
                    }
                };
                Reply::json(
                    200,
                    json!({
                        "session_id": "s1",
                        "revision": self.revision,
                        "injector": self.session_injector,
                        "price": self.price,
                        "key": self.encrypted.then_some(KEY_HEX),
                        "entry": self.entry,
                        "heartbeat_seconds": 60,
                        "files": [
                            { "name": "main.luau", "url": format!("{base}/files/main.luau"), "sha256": checksum("main.luau", MAIN) },
                            { "name": "util.luau", "url": format!("{base}/files/util.luau"), "sha256": checksum("util.luau", UTIL) },
                        ],
                    }),
                )
            }
            ("GET", "/files/main.luau") if self.file_status == 200 && self.encrypted => {
                Reply::bytes(seal(self.revision, "main.luau", MAIN))
            }
            ("GET", "/files/util.luau") if self.file_status == 200 && self.encrypted => {
                Reply::bytes(seal(self.revision, "util.luau", UTIL))
            }
            ("GET", "/files/main.luau") if self.file_status == 200 => Reply::bytes(MAIN),
            ("GET", "/files/util.luau") if self.file_status == 200 => Reply::bytes(UTIL),
            ("GET", p) if p.starts_with("/files/") => Reply::status(self.file_status),
            ("POST", "/launcher/sessions/s1/heartbeat") => {
                match request.json()["stats"]["experience"].as_i64() {
                    Some(9999) => Reply::json(
                        200,
                        json!({ "alive": false, "reason": "insufficient_credits", "microcredits": 0 }),
                    ),
                    _ => Reply::json(200, json!({ "alive": true, "microcredits": 12_000 })),
                }
            }
            ("POST", "/launcher/sessions/s1/end") => Reply::json(200, json!({ "charged": 6_000 })),
            _ => Reply::status(404),
        }
    }
}

fn cache(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("volcren-flow-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn api(server: &FakeServer) -> Api {
    let config = Config {
        api_url: server.url.clone(),
        supabase_url: server.url.clone(),
        anon_key: "anon".into(),
        site_url: String::new(),
        prices_url: String::new(),
    };
    Api::signed_in(config, "token-1")
}

const BUNDLED: &str = "bundled/injector.exe";

fn bundled() -> Pinned {
    Pinned {
        version: crate::update::VERSION.into(),
        path: PathBuf::from(BUNDLED),
    }
}

fn prepare_warned(
    api: &Api,
    script: &StoreScript,
    root: &std::path::Path,
    warned: Option<i64>,
) -> Result<Prepared, String> {
    let injector = bundled();
    session::prepare_warned(
        api,
        script,
        root,
        warned,
        &session::Start {
            injector: &injector,
            bundled: std::path::Path::new(BUNDLED),
            swap_agent: &|_| Ok(()),
        },
    )
}

fn script() -> StoreScript {
    serde_json::from_value(json!({
        "id": SCRIPT_ID, "url": "tempoross", "title": "Tempoross", "price": 180_000, "revision": 4, "can_access": true
    }))
    .unwrap()
}

fn free_script() -> StoreScript {
    serde_json::from_value(json!({
        "id": SCRIPT_ID, "url": "tempoross", "title": "Tempoross", "price": 0, "revision": 4, "can_access": true
    }))
    .unwrap()
}

#[test]
fn a_store_script_runs_from_start_to_end() {
    let fake = Server::healthy().start();
    let api = api(&fake);
    let root = cache("full");

    let prepared = prepare_warned(&api, &script(), &root, None).expect("prepare");
    assert_eq!(prepared.source, MAIN);
    assert_eq!(prepared.session.session_id, "s1");
    let dir = revision_dir(&root, SCRIPT_ID, 4);
    assert_eq!(prepared.entry, dir.join("main.luau"));
    assert_eq!(
        prepared.modules,
        vec![("util.luau".to_owned(), UTIL.to_owned())]
    );
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        0,
        "the revision folder is empty"
    );

    let order: Vec<String> = fake
        .requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.path.split('?').next().unwrap()))
        .collect();
    let position = |needle: &str| {
        order
            .iter()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("{needle} not requested: {order:?}"))
    };
    assert!(position("POST /launcher/sessions") < position("/files/main.luau"));

    let start = fake
        .requests()
        .into_iter()
        .find(|r| r.path == "/launcher/sessions")
        .unwrap();
    assert_eq!(start.header("authorization"), Some("Bearer token-1"));
    assert_eq!(start.header("origin"), Some(fake.url.as_str()));
    assert_eq!(start.json(), json!({ "script_id": SCRIPT_ID }));
    assert_eq!(
        fake.count("POST", "/launcher/sessions/s1/end"),
        0,
        "a good start is not ended"
    );

    let stats = Stats {
        experience: 500,
        gold: 20,
        minutes: 1.0,
        custom: vec![3],
    };
    let beat = api.heartbeat("s1", Some(&stats)).unwrap();
    assert!(beat.alive);
    assert_eq!(beat.microcredits, Some(12_000));
    let sent = fake
        .requests()
        .into_iter()
        .rfind(|r| r.path.ends_with("/heartbeat"))
        .unwrap();
    assert_eq!(
        sent.json(),
        json!({ "stats": { "experience": 500, "gold": 20, "minutes": 1.0, "custom": [3] } })
    );

    let beat = api
        .heartbeat(
            "s1",
            Some(&Stats {
                experience: 9999,
                ..Stats::default()
            }),
        )
        .unwrap();
    assert!(!beat.alive);
    assert_eq!(beat.reason.as_deref(), Some("insufficient_credits"));

    assert_eq!(api.end_session("s1").unwrap().charged, 6_000);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_script_files_download_at_the_same_time() {
    let arrived = std::sync::Arc::new((std::sync::Mutex::new(0), std::sync::Condvar::new()));
    let server = Server::healthy();
    let fake = FakeServer::start(move |base, request| {
        if request.path.starts_with("/files/") {
            let (count, all_in) = &*arrived;
            let mut count = count.lock().unwrap();
            *count += 1;
            all_in.notify_all();
            let (count, _) = all_in
                .wait_timeout_while(count, std::time::Duration::from_secs(5), |count| *count < 2)
                .unwrap();
            if *count < 2 {
                return Reply::status(504);
            }
        }
        server.answer(base, request)
    });
    let root = cache("parallel");
    let prepared = prepare_warned(&api(&fake), &script(), &root, None)
        .expect("both files are requested before either answers");
    assert_eq!(prepared.source, MAIN);
    assert_eq!(
        prepared.modules,
        vec![("util.luau".to_owned(), UTIL.to_owned())]
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn encrypted_files_are_opened_with_the_session_key() {
    let root = cache("encrypted");
    let fake = Server {
        encrypted: true,
        ..Server::healthy()
    }
    .start();
    let prepared = prepare_warned(&api(&fake), &script(), &root, None).expect("prepare");
    assert_eq!(prepared.source, MAIN);
    assert_eq!(
        prepared.modules,
        vec![("util.luau".to_owned(), UTIL.to_owned())]
    );
    assert_eq!(
        fs::read_dir(revision_dir(&root, SCRIPT_ID, 4))
            .unwrap()
            .count(),
        0
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn every_start_downloads_the_files_again() {
    let fake = Server {
        price: 0,
        ..Server::healthy()
    }
    .start();
    let api = api(&fake);
    let root = cache("reuse");
    prepare_warned(&api, &free_script(), &root, None).unwrap();
    prepare_warned(&api, &free_script(), &root, None).unwrap();
    assert_eq!(fake.count("GET", "/files/main.luau"), 2);
    assert_eq!(fake.count("POST", "/launcher/sessions"), 2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_new_revision_removes_the_old_one_from_the_cache() {
    let root = cache("revisions");
    let old = revision_dir(&root, SCRIPT_ID, 4);
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("main.luau"), MAIN).unwrap();
    let new = Server {
        revision: 5,
        price: 0,
        ..Server::healthy()
    }
    .start();
    prepare_warned(&api(&new), &free_script(), &root, None).unwrap();
    assert!(!old.exists());
    assert_eq!(
        fs::read_dir(revision_dir(&root, SCRIPT_ID, 5))
            .unwrap()
            .count(),
        0
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_failed_download_ends_the_session_so_nothing_is_billed() {
    let fake = Server {
        file_status: 500,
        ..Server::healthy()
    }
    .start();
    let root = cache("download-fails");
    let error = prepare_warned(&api(&fake), &script(), &root, None)
        .err()
        .expect("fails");
    assert!(error.contains("Couldn't download"), "{error}");
    assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_entry_file_comes_from_the_server_and_needs_no_particular_name() {
    let fake = Server {
        entry: "util.luau",
        ..Server::healthy()
    }
    .start();
    let root = cache("entry");

    let prepared = prepare_warned(&api(&fake), &script(), &root, None).expect("prepare");
    assert_eq!(prepared.source, UTIL);
    assert_eq!(
        prepared.entry,
        revision_dir(&root, SCRIPT_ID, 4).join("util.luau")
    );
}

#[test]
fn an_entry_that_is_not_one_of_the_files_is_rejected_and_the_session_ended() {
    let fake = Server {
        entry: "gone.luau",
        ..Server::healthy()
    }
    .start();

    let error = prepare_warned(&api(&fake), &script(), &cache("bad_entry"), None)
        .err()
        .expect("must fail");
    assert!(error.contains("gone.luau"), "{error}");
    assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
}

#[test]
fn a_file_with_the_wrong_checksum_is_rejected_and_the_session_ended() {
    let fake = Server {
        wrong_checksum: true,
        ..Server::healthy()
    }
    .start();
    let root = cache("checksum");
    let error = prepare_warned(&api(&fake), &script(), &root, None)
        .err()
        .expect("fails");
    assert!(error.contains("checksum"), "{error}");
    assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn too_few_credits_downloads_nothing_and_ends_nothing() {
    let fake = Server {
        start_status: 402,
        ..Server::healthy()
    }
    .start();
    let root = cache("credits");
    let error = prepare_warned(&api(&fake), &script(), &root, None)
        .err()
        .expect("fails");
    assert!(error.contains("0.03\u{a0}CREDIT needed"), "{error}");
    assert_eq!(fake.count("GET", "/files/"), 0);
    assert_eq!(
        fake.count("POST", "/launcher/sessions/"),
        0,
        "there is no session to end"
    );
    let _ = fs::remove_dir_all(&root);
}

fn community_script() -> StoreScript {
    serde_json::from_value(json!({
        "id": SCRIPT_ID, "url": "tempoross", "title": "Tempoross", "price": 0, "revision": 4, "can_access": true, "community": true
    }))
    .unwrap()
}

fn code(first: char) -> String {
    std::iter::repeat_n(first, 64).collect()
}

#[test]
fn a_redeemed_code_adds_the_script() {
    let fake = Server::healthy().start();
    let redeemed = api(&fake).redeem(&code('a')).expect("redeem");
    assert_eq!(redeemed.script_id, COMMUNITY_ID);
    assert_eq!(redeemed.url.as_deref(), Some("mine"));
    let sent = fake
        .requests()
        .into_iter()
        .find(|r| r.path == "/launcher/scripts/redeem")
        .unwrap();
    assert_eq!(sent.header("authorization"), Some("Bearer token-1"));
    assert_eq!(sent.json(), json!({ "code": code('a') }));
}

#[test]
fn a_code_the_server_refuses_says_why() {
    let fake = Server::healthy().start();
    let api = api(&fake);
    assert_eq!(
        api.redeem(&code('b')).unwrap_err(),
        ApiError::Server("This share code has already been used.".into())
    );
    assert_eq!(
        api.redeem(&code('c')).unwrap_err().to_string(),
        "This share code has expired."
    );
    assert_eq!(
        api.redeem(&code('d')).unwrap_err().to_string(),
        "Too many failed attempts. Try again later."
    );
    assert_eq!(
        api.redeem(&code('e')).unwrap_err(),
        ApiError::NotFound("This share code is not valid.".into())
    );
}

#[test]
fn a_granted_script_can_be_removed_from_the_account() {
    let fake = Server::healthy().start();
    let api = api(&fake);
    assert!(api.remove_grant(COMMUNITY_ID).unwrap().removed);
    assert_eq!(
        fake.count("DELETE", &format!("/launcher/scripts/{COMMUNITY_ID}/grant")),
        1
    );
    let sent = fake
        .requests()
        .into_iter()
        .find(|r| r.method == "DELETE")
        .unwrap();
    assert_eq!(sent.header("authorization"), Some("Bearer token-1"));
    assert!(matches!(
        api.remove_grant(SCRIPT_ID),
        Err(ApiError::NotFound(_))
    ));
}

#[test]
fn an_id_that_isnt_plain_never_reaches_the_server() {
    let fake = Server::healthy().start();
    let api = api(&fake);
    for id in ["", "../me", "a/b", "a?b=1", "a b"] {
        assert!(
            matches!(api.remove_grant(id), Err(ApiError::NotFound(_))),
            "{id:?}"
        );
    }
    assert_eq!(fake.count("DELETE", ""), 0);
}

#[test]
fn the_list_carries_the_community_tag_and_the_filter_asks_for_it() {
    let fake = Server {
        role: "tester",
        ..Server::healthy()
    }
    .start();
    let api = api(&fake);

    let all = api.scripts(false).unwrap();
    assert_eq!(all.len(), 2);
    assert!(!all[0].community && !all[0].granted);
    assert!(all[1].community && all[1].granted);
    assert_eq!(crate::store::origin_label(&all[0]), "official");
    assert_eq!(crate::store::origin_label(&all[1]), "community");
    assert!(
        !fake.requests().iter().any(|r| r.path.contains("community")),
        "the default list doesn't ask for the filter"
    );

    let community = api.scripts(true).unwrap();
    assert_eq!(
        community
            .iter()
            .map(|s| s.title.as_str())
            .collect::<Vec<_>>(),
        ["Mine"]
    );
    assert_eq!(fake.count("GET", "/launcher/scripts?community=true"), 1);

    let page = api.script_page(true, crate::api::SCRIPT_PAGE).unwrap();
    assert_eq!(page.scripts.len(), 1);
    assert!(!page.more, "a reply without more is the last page");
    assert_eq!(
        fake.count("GET", "/launcher/scripts?offset=50&limit=50&community=true"),
        1
    );
}

#[test]
fn a_community_script_runs_only_at_the_revision_the_user_was_warned_about() {
    let root = cache("warned");
    let fake = Server::healthy().start();

    let prepared = prepare_warned(&api(&fake), &community_script(), &root, Some(4)).expect("runs");
    assert_eq!(prepared.session.revision, 4);
    assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 0);
    let _ = fs::remove_dir_all(&root);

    let fake = Server {
        revision: 5,
        ..Server::healthy()
    }
    .start();
    let root = cache("warned-new-revision");
    let error = prepare_warned(&api(&fake), &community_script(), &root, Some(4))
        .err()
        .expect("refused");
    assert!(error.contains("new revision"), "{error}");
    assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
    assert_eq!(fake.count("GET", "/files/"), 0);
    assert!(!revision_dir(&root, SCRIPT_ID, 5).exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_community_script_never_runs_without_a_warning() {
    let fake = Server::healthy().start();
    let root = cache("unwarned");
    assert!(prepare_warned(&api(&fake), &community_script(), &root, None).is_err());
    assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
    assert_eq!(fake.count("GET", "/files/"), 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_restart_ends_the_old_session_and_starts_nothing() {
    let fake = Server::healthy().start();
    let api = api(&fake);

    let restart = restart_listing(&api, "s1", SCRIPT_ID, false, Some(4))
        .expect("listing")
        .expect("listed");
    assert_eq!(restart.script.id, SCRIPT_ID);
    let posts: Vec<String> = fake
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .map(|r| r.path)
        .collect();
    assert_eq!(posts, ["/launcher/sessions/s1/end"]);
}

#[test]
fn a_restart_of_a_script_no_longer_listed_finds_nothing() {
    let fake = Server::healthy().start();
    let api = api(&fake);

    let found = restart_listing(&api, "s1", "not-listed", false, None).expect("listing");
    assert_eq!(found, None);
}

#[test]
fn a_restart_reads_the_manifest_only_when_the_live_revision_is_not_cached() {
    let fake = Server::healthy().start();
    let cached = restart_listing(&api(&fake), "s1", SCRIPT_ID, false, Some(4))
        .expect("listing")
        .expect("listed");
    assert_eq!(cached.manifest, None);
    assert_eq!(
        fake.count("GET", &format!("/launcher/scripts/{SCRIPT_ID}/manifest")),
        0
    );

    let published = restart_listing(&api(&fake), "s1", SCRIPT_ID, false, Some(3))
        .expect("listing")
        .expect("listed");
    assert_eq!(published.manifest.expect("manifest").revision, 4);
    assert_eq!(
        fake.count("GET", &format!("/launcher/scripts/{SCRIPT_ID}/manifest")),
        1
    );
}

#[test]
fn a_restart_of_a_community_script_asks_for_the_list_the_account_may_read() {
    let fake = Server::healthy().start();
    let restart = restart_listing(&api(&fake), "s1", COMMUNITY_ID, true, None)
        .expect("listing")
        .expect("listed");
    assert!(restart.script.community);
    assert_eq!(fake.count("GET", "/launcher/scripts?community=true"), 0);

    let fake = Server {
        role: "tester",
        ..Server::healthy()
    }
    .start();
    assert!(
        restart_listing(&api(&fake), "s1", COMMUNITY_ID, true, None)
            .expect("listing")
            .is_some()
    );
    assert_eq!(fake.count("GET", "/launcher/scripts?community=true"), 1);
}

#[test]
fn a_quote_comes_with_the_balance_of_now() {
    let fake = Server {
        microcredits: 50_000,
        ..Server::healthy()
    }
    .start();
    let root = cache("quote");
    let quoted =
        session::quote(&api(&fake), std::path::Path::new(BUNDLED), SCRIPT_ID).expect("quote");
    assert_eq!(quoted.me.microcredits, 50_000);
    assert_eq!(
        start_block(&script(), &quoted.quote, quoted.me.microcredits),
        None
    );
    assert_eq!(fake.count("POST", "/launcher/sessions"), 0);
    let _ = fs::remove_dir_all(&root);
}

fn quote(price: i64, fee: i64, required: i64) -> Quote {
    Quote {
        price,
        rank: i64::from(fee > 0),
        fee,
        required,
        injector: Some(crate::update::VERSION.into()),
    }
}

#[test]
fn a_restart_asks_only_when_the_price_changed_or_a_fee_applies() {
    assert!(!asks_first(Some(180_000), &quote(180_000, 0, 30_000)));
    assert!(
        asks_first(Some(180_000), &quote(240_000, 0, 40_000)),
        "dearer"
    );
    assert!(
        asks_first(Some(180_000), &quote(120_000, 0, 20_000)),
        "cheaper"
    );
    assert!(
        asks_first(Some(180_000), &quote(180_000, 3_000_000, 30_695)),
        "an extra session"
    );
    assert!(!asks_first(Some(0), &quote(0, 0, 0)));
}

#[test]
fn a_new_run_asks_only_when_a_fee_applies() {
    assert!(!asks_first(None, &quote(180_000, 0, 30_000)));
    assert!(asks_first(None, &quote(180_000, 3_000_000, 30_695)));
    assert!(
        asks_first(None, &quote(0, 3_000_000, 695)),
        "a free script's extra session"
    );
}

#[test]
fn a_start_is_refused_without_the_balance_or_the_access() {
    assert_eq!(
        start_block(&script(), &quote(180_000, 0, 30_000), 30_000),
        None
    );
    assert!(start_block(&script(), &quote(180_000, 0, 30_000), 29_999).is_some());

    let mut gone = script();
    gone.can_access = false;
    assert!(start_block(&gone, &quote(180_000, 0, 30_000), 30_000).is_some());

    let mut unpublished = script();
    unpublished.revision = None;
    assert!(start_block(&unpublished, &quote(180_000, 0, 30_000), 30_000).is_some());
}

#[test]
fn a_quote_names_the_injector_the_live_revision_runs_on() {
    let fake = Server::healthy().start();
    let quoted =
        session::quote(&api(&fake), std::path::Path::new(BUNDLED), SCRIPT_ID).expect("quote");
    assert_eq!(
        quoted.injector,
        Ok(bundled()),
        "this release's own injector needs no download"
    );
    assert_eq!(fake.count("GET", "/storage/"), 0);
}

#[test]
fn a_live_revision_without_a_supported_injector_is_refused_before_anything_is_billed() {
    let fake = Server {
        quoted_injector: None,
        ..Server::healthy()
    }
    .start();
    let quoted =
        session::quote(&api(&fake), std::path::Path::new(BUNDLED), SCRIPT_ID).expect("quote");
    assert_eq!(quoted.injector, Err(session::UNSUPPORTED.to_owned()));
    assert_eq!(
        start_block(&script(), &quoted.quote, 1_000_000),
        Some(session::UNSUPPORTED.to_owned())
    );
    assert_eq!(fake.count("POST", "/launcher/sessions"), 0);
}

#[test]
fn the_agent_is_swapped_before_the_session_starts() {
    let fake = Server::healthy().start();
    let api = api(&fake);
    let root = cache("swap");
    let injector = bundled();
    let sessions_at_swap = std::cell::Cell::new(None);
    let swap = |pinned: &Pinned| {
        assert_eq!(pinned, &bundled());
        sessions_at_swap.set(Some(fake.count("POST", "/launcher/sessions")));
        Ok(())
    };
    let prepared = session::prepare_warned(
        &api,
        &script(),
        &root,
        None,
        &session::Start {
            injector: &injector,
            bundled: std::path::Path::new(BUNDLED),
            swap_agent: &swap,
        },
    )
    .expect("prepare");
    assert_eq!(sessions_at_swap.get(), Some(0));
    assert_eq!(prepared.injector, bundled());

    let refused = |_: &Pinned| Err("the client is gone".to_owned());
    let error = session::prepare_warned(
        &api,
        &script(),
        &root,
        None,
        &session::Start {
            injector: &injector,
            bundled: std::path::Path::new(BUNDLED),
            swap_agent: &refused,
        },
    )
    .err()
    .expect("refused");
    assert_eq!(error, "the client is gone");
    assert_eq!(
        fake.count("POST", "/launcher/sessions"),
        1,
        "no session for a failed swap"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_session_on_an_injector_that_cant_be_had_is_ended() {
    let fake = Server {
        session_injector: "2026.01.01-missing",
        ..Server::healthy()
    }
    .start();
    let root = cache("missing-injector");
    let error = prepare_warned(&api(&fake), &script(), &root, None)
        .err()
        .expect("fails");
    assert!(error.contains("2026.01.01-missing"), "{error}");
    assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
    let _ = fs::remove_dir_all(&root);
}
