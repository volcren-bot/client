use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::wake::Wake;

pub const STORAGE_KEY: &str = "notifications";
pub const SCRIPT_LIMIT: usize = 5;
pub const SCRIPT_WINDOW: Duration = Duration::from_secs(60);
const URL_MAX: usize = 2048;
const WAITING_MAX: usize = 50;
const TIMEOUT: Duration = Duration::from_secs(15);
const RATE_LIMIT_RETRIES: u32 = 3;
const RATE_LIMIT_WAIT_MAX: Duration = Duration::from_secs(60);
const DESCRIPTION_MAX: usize = 2000;
const ERROR_BODY_MAX: usize = 200;
const SENDER_NAME: &str = "VOLCREN";

const GREEN: u32 = 0x9ece6a;
const GOLD: u32 = 0xe0af68;
const PURPLE: u32 = 0xbb9af7;
const BLUE: u32 = 0x7aa2f7;
const RED: u32 = 0xf7768e;
const GREY: u32 = 0xa9b1d6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Announce {
    #[default]
    #[serde(alias = "Named")]
    Anonymous,
    Off,
}

impl Announce {
    pub const ALL: [Self; 2] = [Self::Anonymous, Self::Off];

    pub fn text(self) -> &'static str {
        match self {
            Self::Anonymous => "Anonymously",
            Self::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    LevelUps,
    Drops,
    RunEnded,
    Messages,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::LevelUps, Self::Drops, Self::RunEnded, Self::Messages];

    fn noun(self) -> &'static str {
        match self {
            Self::LevelUps => "Level ups",
            Self::Drops => "Drops",
            Self::RunEnded => "Run endings",
            Self::Messages => "Script messages",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub url: String,
    pub level_ups: bool,
    pub level_ups_url: String,
    pub min_level: i64,
    pub drops: bool,
    pub drops_url: String,
    pub min_value: u64,
    pub run_ended: bool,
    pub run_ended_url: String,
    pub messages: bool,
    pub messages_url: String,
    pub discord: Announce,
    pub discord_levels: bool,
    pub discord_drops: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            url: String::new(),
            level_ups: true,
            level_ups_url: String::new(),
            min_level: 1,
            drops: true,
            drops_url: String::new(),
            min_value: 0,
            run_ended: true,
            run_ended_url: String::new(),
            messages: true,
            messages_url: String::new(),
            discord: Announce::default(),
            discord_levels: true,
            discord_drops: true,
        }
    }
}

impl Settings {
    pub fn url_mut(&mut self, kind: Option<Kind>) -> &mut String {
        match kind {
            None => &mut self.url,
            Some(Kind::LevelUps) => &mut self.level_ups_url,
            Some(Kind::Drops) => &mut self.drops_url,
            Some(Kind::RunEnded) => &mut self.run_ended_url,
            Some(Kind::Messages) => &mut self.messages_url,
        }
    }

    pub fn url(&self, kind: Option<Kind>) -> &str {
        match kind {
            None => &self.url,
            Some(Kind::LevelUps) => &self.level_ups_url,
            Some(Kind::Drops) => &self.drops_url,
            Some(Kind::RunEnded) => &self.run_ended_url,
            Some(Kind::Messages) => &self.messages_url,
        }
    }

    pub fn enabled(&self, kind: Kind) -> bool {
        match kind {
            Kind::LevelUps => self.level_ups,
            Kind::Drops => self.drops,
            Kind::RunEnded => self.run_ended,
            Kind::Messages => self.messages,
        }
    }

    pub fn target(&self, kind: Option<Kind>) -> &str {
        let own = self.url(kind).trim();
        if own.is_empty() { self.url.trim() } else { own }
    }

    pub fn wants(&self, event: Event) -> Option<Event> {
        match event {
            Event::LevelUps(levels) if self.level_ups => {
                let levels: Vec<_> = levels
                    .into_iter()
                    .filter(|(_, level)| *level >= self.min_level)
                    .collect();
                (!levels.is_empty()).then_some(Event::LevelUps(levels))
            }
            Event::Drop { value, notable, .. }
                if self.drops && (notable || value >= self.min_value) =>
            {
                Some(event)
            }
            Event::Message(_) if self.messages => Some(event),
            Event::RunEnded(_) if self.run_ended => Some(event),
            Event::Test(_) => Some(event),
            _ => None,
        }
    }
}

pub fn check_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() {
        return Ok(());
    }
    if url.len() > URL_MAX || url.contains(char::is_whitespace) {
        return Err("That isn't a valid URL.".into());
    }
    let uri: ureq::http::Uri = url
        .parse()
        .map_err(|_| "That isn't a valid URL.".to_owned())?;
    if uri.scheme_str() != Some("https") {
        return Err("Use an https:// URL.".into());
    }
    if uri.authority().is_none_or(|a| a.as_str().contains('@')) || uri.host().is_none() {
        return Err("That isn't a valid URL.".into());
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ending {
    Finished(Option<String>),
    Blocked(Option<String>),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    LevelUps(Vec<(String, i64)>),
    Drop {
        item: String,
        quantity: u64,
        value: u64,
        notable: bool,
        id: Option<u32>,
    },
    Message(String),
    RunEnded(Ending),
    Test(Option<Kind>),
}

impl Event {
    pub fn kind(&self) -> Option<Kind> {
        match self {
            Self::LevelUps(_) => Some(Kind::LevelUps),
            Self::Drop { .. } => Some(Kind::Drops),
            Self::RunEnded(_) => Some(Kind::RunEnded),
            Self::Message(_) => Some(Kind::Messages),
            Self::Test(kind) => *kind,
        }
    }

    pub fn from_script(notification: injector::form::Notification) -> Self {
        match notification {
            injector::form::Notification::Drop {
                item,
                quantity,
                value,
                notable,
                id,
            } => Self::Drop {
                item,
                quantity,
                value,
                notable,
                id,
            },
            injector::form::Notification::Message { text } => Self::Message(text),
        }
    }
}

pub fn achievements(
    event: &Event,
    announcements: &injector::manifest::Announcements,
) -> Vec<crate::api::models::Achievement> {
    use crate::api::models::Achievement;
    match event {
        Event::LevelUps(levels) => levels
            .iter()
            .filter(|(skill, _)| announcements.skill(skill))
            .map(|(skill, level)| Achievement::Level {
                skill: skill.clone(),
                level: *level,
            })
            .collect(),
        Event::Drop {
            id: Some(id),
            quantity,
            ..
        } if announcements.drop(*id) => vec![Achievement::Drop {
            item_id: *id,
            quantity: *quantity,
        }],
        _ => Vec::new(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub event: Event,
    pub script: Option<String>,
}

#[derive(Default)]
pub struct Allowance(VecDeque<Instant>);

impl Allowance {
    pub fn take(&mut self, now: Instant) -> bool {
        while self
            .0
            .front()
            .is_some_and(|sent| now.duration_since(*sent) >= SCRIPT_WINDOW)
        {
            self.0.pop_front();
        }
        if self.0.len() >= SCRIPT_LIMIT {
            return false;
        }
        self.0.push_back(now);
        true
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '*'
                | '_'
                | '~'
                | '`'
                | '|'
                | '>'
                | '['
                | ']'
                | '('
                | ')'
                | '#'
                | '<'
                | '@'
                | ':'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

fn thousands(n: u64) -> String {
    crate::xp::thousands(i64::try_from(n).unwrap_or(i64::MAX))
}

fn with_reason(lead: &str, reason: Option<&String>) -> String {
    match reason {
        Some(reason) => format!("{lead}\n{}", escape(reason)),
        None => lead.to_owned(),
    }
}

pub fn body(notice: &Notice) -> Value {
    let (title, description, color) = match &notice.event {
        Event::LevelUps(levels) => (
            if levels.len() == 1 {
                "Level up"
            } else {
                "Level ups"
            }
            .to_owned(),
            levels
                .iter()
                .map(|(skill, level)| format!("{} reached level {level}.", escape(skill)))
                .collect::<Vec<_>>()
                .join("\n"),
            GREEN,
        ),
        Event::Drop {
            item,
            quantity,
            value,
            notable,
            ..
        } => {
            let stack = match quantity {
                1 => escape(item),
                n => format!("{} × {}", thousands(*n), escape(item)),
            };
            let worth = match value {
                0 => String::new(),
                v => format!(" ({} coins)", thousands(*v)),
            };
            (
                if *notable { "Notable drop" } else { "Drop" }.to_owned(),
                format!("{stack}{worth}"),
                if *notable { PURPLE } else { GOLD },
            )
        }
        Event::Message(text) => ("Message".to_owned(), escape(text), GREY),
        Event::RunEnded(Ending::Finished(reason)) => (
            "Run finished".to_owned(),
            with_reason("The script finished.", reason.as_ref()),
            BLUE,
        ),
        Event::RunEnded(Ending::Blocked(reason)) => (
            "Run stopped".to_owned(),
            with_reason("The script can't go on.", reason.as_ref()),
            GOLD,
        ),
        Event::RunEnded(Ending::Failed(error)) => (
            "Run failed".to_owned(),
            with_reason("The script failed.", Some(error)),
            RED,
        ),
        Event::Test(kind) => (
            "Test".to_owned(),
            format!(
                "{} from the VOLCREN loader reach this channel.",
                kind.map_or("Notifications", Kind::noun)
            ),
            BLUE,
        ),
    };
    let mut embed = json!({
        "title": title,
        "description": clip(&description, DESCRIPTION_MAX),
        "color": color,
    });
    if let Some(script) = &notice.script {
        embed["footer"] = json!({ "text": clip(script, 200) });
    }
    json!({
        "username": SENDER_NAME,
        "embeds": [embed],
        "allowed_mentions": { "parse": [] },
    })
}

struct Job {
    url: String,
    body: Value,
    test: bool,
}

pub struct Outcome {
    pub test: bool,
    pub result: Result<(), String>,
}

pub struct Notifier {
    pub settings: Settings,
    jobs: Option<SyncSender<Job>>,
    outcomes: Receiver<Outcome>,
    pub last: Option<Outcome>,
    testing: Option<Option<Kind>>,
}

impl Notifier {
    pub fn new(settings: Settings, wake: Wake) -> Self {
        let (jobs, waiting) = sync_channel::<Job>(WAITING_MAX);
        let (done, outcomes) = channel();
        let started = thread::Builder::new()
            .name("notifications".into())
            .spawn(move || {
                let agent: ureq::Agent = crate::http::user_agent_builder(TIMEOUT)
                    .http_status_as_error(false)
                    .max_redirects(0)
                    .build()
                    .into();
                for job in waiting {
                    let result = deliver(&agent, &job.url, &job.body);
                    if done
                        .send(Outcome {
                            test: job.test,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                    wake.wake();
                }
            })
            .is_ok();
        Self {
            settings,
            jobs: started.then_some(jobs),
            outcomes,
            last: None,
            testing: None,
        }
    }

    pub fn testing(&self) -> bool {
        self.testing.is_some()
    }

    pub fn testing_for(&self, kind: Option<Kind>) -> bool {
        self.testing == Some(kind)
    }

    pub fn send(&mut self, notice: Notice) -> Result<(), String> {
        let Some(event) = self.settings.wants(notice.event.clone()) else {
            return Ok(());
        };
        let url = self.settings.target(event.kind()).to_owned();
        if url.is_empty() || check_url(&url).is_err() {
            return Ok(());
        }
        self.queue(url, Notice { event, ..notice }, false)
    }

    pub fn test(&mut self, kind: Option<Kind>) -> Result<(), String> {
        let url = self.settings.target(kind).to_owned();
        check_url(&url)?;
        if url.is_empty() {
            return Err("Enter a webhook URL first.".into());
        }
        let notice = Notice {
            event: Event::Test(kind),
            script: None,
        };
        self.queue(url, notice, true)?;
        self.testing = Some(kind);
        Ok(())
    }

    fn queue(&mut self, url: String, notice: Notice, test: bool) -> Result<(), String> {
        let job = Job {
            url,
            body: body(&notice),
            test,
        };
        let Some(jobs) = &self.jobs else {
            return Err("Notifications can't be sent: their thread didn't start.".into());
        };
        match jobs.try_send(job) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                Err("Too many notifications are waiting; one was dropped.".into())
            }
            Err(TrySendError::Disconnected(_)) => {
                Err("Notifications can't be sent: their thread stopped.".into())
            }
        }
    }

    pub fn poll(&mut self) -> Vec<String> {
        let mut failures = Vec::new();
        while let Ok(outcome) = self.outcomes.try_recv() {
            if outcome.test {
                self.testing = None;
            }
            if let Err(error) = &outcome.result {
                failures.push(format!("Couldn't send a notification: {error}"));
            }
            self.last = Some(outcome);
        }
        failures
    }
}

fn deliver(agent: &ureq::Agent, url: &str, body: &Value) -> Result<(), String> {
    let hide = |text: String| text.replace(url, "the webhook URL");
    for _ in 0..=RATE_LIMIT_RETRIES {
        let mut response = agent
            .post(url)
            .send_json(body)
            .map_err(|e| hide(e.to_string()))?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let header_wait = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<f64>().ok());
        let text = response
            .body_mut()
            .with_config()
            .limit(64 * 1024)
            .read_to_string()
            .unwrap_or_default();
        if status == 429 {
            let wait = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v.get("retry_after").and_then(Value::as_f64))
                .or(header_wait)
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map_or(Duration::from_secs(1), Duration::from_secs_f64);
            if wait > RATE_LIMIT_WAIT_MAX {
                return Err("the webhook is rate limited for too long".into());
            }
            thread::sleep(wait);
            continue;
        }
        let said = clip(text.trim(), ERROR_BODY_MAX);
        return Err(hide(if said.is_empty() {
            format!("the webhook answered {status}")
        } else {
            format!("the webhook answered {status}: {said}")
        }));
    }
    Err("the webhook kept rate limiting".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(event: Event) -> Notice {
        Notice {
            event,
            script: Some("Shopper".into()),
        }
    }

    #[test]
    fn urls_must_be_https_with_a_host() {
        assert!(check_url("").is_ok());
        assert!(check_url("https://discord.com/api/webhooks/1/abc").is_ok());
        assert!(check_url("http://discord.com/api/webhooks/1/abc").is_err());
        assert!(check_url("https://user:pass@example.com/hook").is_err());
        assert!(check_url("https:///hook").is_err());
        assert!(check_url("https://example.com/a b").is_err());
        assert!(check_url("discord.com/api/webhooks").is_err());
    }

    #[test]
    fn settings_that_named_the_account_still_load_and_name_nobody() {
        let old = r#"(url: "https://example.com/hook", label: SavedName, discord: Named)"#;
        let settings: Settings = ron::from_str(old).unwrap();
        assert_eq!(settings.url, "https://example.com/hook");
        assert_eq!(settings.discord, Announce::Anonymous);
    }

    #[test]
    fn filters_follow_the_settings() {
        let settings = Settings {
            min_level: 70,
            min_value: 100_000,
            ..Settings::default()
        };
        assert_eq!(
            settings.wants(Event::LevelUps(vec![
                ("Mining".into(), 69),
                ("Fishing".into(), 70)
            ])),
            Some(Event::LevelUps(vec![("Fishing".into(), 70)]))
        );
        assert_eq!(
            settings.wants(Event::LevelUps(vec![("Mining".into(), 50)])),
            None
        );
        let drop = |value, notable| Event::Drop {
            item: "Whip".into(),
            quantity: 1,
            value,
            notable,
            id: None,
        };
        assert_eq!(settings.wants(drop(99_999, false)), None);
        assert!(settings.wants(drop(100_000, false)).is_some());
        assert!(settings.wants(drop(0, true)).is_some());
        let off = Settings {
            drops: false,
            messages: false,
            run_ended: false,
            level_ups: false,
            ..Settings::default()
        };
        assert_eq!(off.wants(drop(0, true)), None);
        assert_eq!(off.wants(Event::Message("hi".into())), None);
        assert_eq!(off.wants(Event::RunEnded(Ending::Failed("x".into()))), None);
        assert_eq!(
            off.wants(Event::LevelUps(vec![("Mining".into(), 99)])),
            None
        );
    }

    #[test]
    fn only_what_the_manifest_lists_is_announced() {
        use crate::api::models::Achievement;
        let announcements = injector::manifest::Announcements {
            skills: vec!["Mining".into()],
            drops: vec![4151],
            uniques: vec![12922],
        };
        assert_eq!(
            achievements(
                &Event::LevelUps(vec![("Mining".into(), 85), ("Hitpoints".into(), 90)]),
                &announcements
            ),
            vec![Achievement::Level {
                skill: "Mining".into(),
                level: 85
            }]
        );
        let drop = |id| Event::Drop {
            item: "Abyssal whip".into(),
            quantity: 2,
            value: 0,
            notable: false,
            id,
        };
        assert_eq!(
            achievements(&drop(Some(4151)), &announcements),
            vec![Achievement::Drop {
                item_id: 4151,
                quantity: 2
            }]
        );
        assert_eq!(
            achievements(&drop(Some(12922)), &announcements),
            vec![Achievement::Drop {
                item_id: 12922,
                quantity: 2
            }]
        );
        assert!(achievements(&drop(Some(995)), &announcements).is_empty());
        assert!(achievements(&drop(None), &announcements).is_empty());
        assert!(achievements(&Event::Message("hi".into()), &announcements).is_empty());
        assert_eq!(
            serde_json::to_value(Achievement::Drop {
                item_id: 4151,
                quantity: 2
            })
            .unwrap(),
            json!({ "kind": "drop", "item_id": 4151, "quantity": 2 })
        );
        assert_eq!(
            serde_json::to_value(Achievement::Level {
                skill: "Mining".into(),
                level: 85
            })
            .unwrap(),
            json!({ "kind": "level", "skill": "Mining", "level": 85 })
        );
    }

    #[test]
    fn the_body_is_a_discord_embed_that_pings_no_one() {
        let body = body(&notice(Event::Drop {
            item: "Dragon_bones @everyone".into(),
            quantity: 2500,
            value: 6_250_000,
            notable: false,
            id: Some(536),
        }));
        assert_eq!(body["allowed_mentions"]["parse"], json!([]));
        let embed = &body["embeds"][0];
        assert_eq!(embed["title"], "Drop");
        assert_eq!(
            embed["description"],
            "2,500 × Dragon\\_bones \\@everyone (6,250,000 coins)"
        );
        assert_eq!(embed["footer"]["text"], "Shopper");
    }

    #[test]
    fn a_notice_without_a_script_has_no_footer() {
        let body = body(&Notice {
            event: Event::Test(None),
            script: None,
        });
        assert!(body["embeds"][0].get("footer").is_none());
    }

    #[test]
    fn level_ups_share_one_message() {
        let body = body(&notice(Event::LevelUps(vec![
            ("Mining".into(), 70),
            ("Smithing".into(), 41),
        ])));
        assert_eq!(body["embeds"][0]["title"], "Level ups");
        assert_eq!(
            body["embeds"][0]["description"],
            "Mining reached level 70.\nSmithing reached level 41."
        );
    }

    #[test]
    fn scripts_get_five_notifications_a_minute() {
        let mut allowance = Allowance::default();
        let start = Instant::now();
        assert!((0..SCRIPT_LIMIT).all(|_| allowance.take(start)));
        assert!(!allowance.take(start + Duration::from_secs(59)));
        assert!(allowance.take(start + SCRIPT_WINDOW));
    }

    #[test]
    fn nothing_is_queued_without_a_url() {
        let mut notifier = Notifier::new(Settings::default(), Wake::default());
        assert!(notifier.send(notice(Event::Message("hi".into()))).is_ok());
        assert!(notifier.test(None).is_err());
        assert!(notifier.test(Some(Kind::Drops)).is_err());
        assert!(!notifier.testing());
    }

    #[test]
    fn a_kind_without_its_own_url_uses_the_main_one() {
        let settings = Settings {
            url: "https://discord.com/api/webhooks/1/main".into(),
            drops_url: " https://discord.com/api/webhooks/2/loot ".into(),
            ..Settings::default()
        };
        assert_eq!(
            settings.target(Some(Kind::Drops)),
            "https://discord.com/api/webhooks/2/loot"
        );
        assert_eq!(
            settings.target(Some(Kind::LevelUps)),
            "https://discord.com/api/webhooks/1/main"
        );
        assert_eq!(
            settings.target(None),
            "https://discord.com/api/webhooks/1/main"
        );
        let only_drops = Settings {
            drops_url: "https://discord.com/api/webhooks/2/loot".into(),
            ..Settings::default()
        };
        assert_eq!(only_drops.target(Some(Kind::Messages)), "");
        assert_eq!(
            only_drops.target(Some(Kind::Drops)),
            "https://discord.com/api/webhooks/2/loot"
        );
    }
}
