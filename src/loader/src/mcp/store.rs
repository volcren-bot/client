use std::{path::Path, sync::TryLockError, sync::atomic::Ordering};

use injector::{manifest::Manifest, proxy_state};
use loader::backend::{self, Settings, Target};
use serde_json::{Map, Value, json};

use super::{Context, RUN_WAIT, given_settings, loaded, loot_picks, pid, pretty, required, runs};
use super::{first_page, host, saved, text, wait};
use crate::api::{
    Api, StartedSession, StoreScript,
    models::{API_VERSION, Me, Quote, credits_label, fee_per_hour},
};
use crate::approval::{self, Answer, Ask, Reply};
use crate::form::Form;
use crate::layouts::{self, Kind, Known, Layouts};
use crate::script::Launch;
use crate::session;

const KINDS: [Kind; 3] = [Kind::Equipment, Kind::Inventory, Kind::Prayer];

pub fn scripts(context: &Context, args: &Value) -> Result<String, String> {
    let (script, query) = (text(args, "script")?, text(args, "query")?);
    let api = context.signed_in()?;
    match script {
        Some(id) => pretty(&details(api, id.trim())?),
        None => pretty(&list(api, query.unwrap_or_default())?),
    }
}

fn list(api: &Api, query: &str) -> Result<Value, String> {
    let me = api.me().map_err(|e| e.to_string())?;
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let scripts: Vec<Value> = api
        .scripts(false)
        .map_err(|e| e.to_string())?
        .iter()
        .filter(|s| !s.community && s.revision.is_some())
        .filter(|s| {
            let about =
                format!("{} {} {}", s.title, s.description, s.categories.join(" ")).to_lowercase();
            words.iter().all(|word| about.contains(word))
        })
        .map(|s| {
            json!({
                "id": s.id,
                "title": s.title,
                "description": s.description,
                "categories": s.categories,
                "price": price(s.price as f64),
                "blocked": s.blocked(me.microcredits, me.min_balance_minutes),
            })
        })
        .collect();
    Ok(json!({ "scripts": scripts }))
}

fn price(microcredits: f64) -> String {
    if microcredits > 0.0 {
        format!("{} per hour", credits_label(microcredits))
    } else {
        "free".into()
    }
}

fn find(api: &Api, id: &str) -> Result<StoreScript, String> {
    let script = api
        .scripts(false)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| {
            format!("There's no store script with the id {id}. Call store_scripts for the list.")
        })?;
    if script.community {
        return Err(format!(
            "{} is a community script, which agents can't run. The user can run it from the loader.",
            script.title
        ));
    }
    Ok(script)
}

fn manifest(api: &Api, script: &StoreScript) -> Result<Manifest, String> {
    let fetched = api.manifest(&script.id).map_err(|e| e.to_string())?;
    Manifest::parse(fetched.manifest)
}

fn saved_layouts() -> Layouts {
    layouts::load_saved(&crate::storage::Storage::open(), None).0
}

fn details(api: &Api, id: &str) -> Result<Value, String> {
    let script = find(api, id)?;
    let (manifest, me, quote, about) = std::thread::scope(|scope| {
        let manifest = scope.spawn(|| manifest(api, &script));
        let me = scope.spawn(|| api.me());
        let quote = scope.spawn(|| api.quote(&script.id));
        let about = api.content(&script.id);
        (
            session::joined(manifest),
            session::joined(me),
            session::joined(quote),
            about,
        )
    });
    let (manifest, me) = (manifest?, me.map_err(|e| e.to_string())?);
    let quote = quote.map_err(|e| e.to_string())?;
    let about = about.map_err(|e| e.to_string())?.content;
    let mut out = json!({
        "id": script.id,
        "title": script.title,
        "description": script.description,
        "about": about,
        "price": price(quote.price as f64),
        "extra_session_fee": price(fee_per_hour(quote.fee, me.minutes_per_month)),
        "blocked": session::start_block(&script, &quote, me.microcredits),
        "settings": manifest.settings.as_ref().map_or(&[][..], injector::form::fields),
        "defaults": manifest.defaults(),
    });
    if let Some(spec) = manifest.settings {
        let form = Form::new(spec, None);
        let saved = saved_layouts();
        for kind in KINDS.into_iter().filter(|kind| form.has_layout(*kind)) {
            out["saved_layouts"][kind.label().to_lowercase()] = json!(kind.names(&saved));
        }
    }
    Ok(out)
}

fn values(
    manifest: &Manifest,
    given: &Map<String, Value>,
    layouts: &Layouts,
    describe: impl Fn(&[i32]) -> Result<Known, String>,
) -> Result<(Value, Vec<String>), String> {
    let spec = manifest
        .settings
        .clone()
        .unwrap_or_else(|| json!({ "fields": [] }));
    let (mut filled, notes) = loot_picks(injector::form::fields(&spec), given);
    filled.extend(given.clone());
    let form = Form::new(spec, Some(&filled));
    let mut refused = form.refused(given, layouts);
    if refused.is_empty() {
        let required: Vec<i32> = KINDS
            .into_iter()
            .flat_map(|kind| form.rules(kind).unknown(&Known::new()))
            .collect();
        let known = if required.is_empty() {
            Known::new()
        } else {
            describe(&required)?
        };
        let values = form.submitted(layouts, &known);
        refused.extend(
            given
                .iter()
                .filter(|(id, value)| value.is_string() && values[id.as_str()].is_null())
                .map(|(id, value)| {
                    format!(
                        "the layout {value} for \"{id}\" has no room for the items the script needs"
                    )
                }),
        );
        if refused.is_empty() {
            return Ok((values, notes));
        }
    }
    Err(format!(
        "These settings can't be used, so nothing was started: {}. store_scripts with this script's id lists its settings.",
        refused.join("; ")
    ))
}

fn costs_credits(quote: &Quote) -> bool {
    quote.price > 0 || quote.fee > 0
}

fn dearer(session: &StartedSession, quote: &Quote) -> bool {
    session.price > quote.price || session.fee > quote.fee
}

fn approve(
    context: &Context,
    me: &Me,
    quote: &Quote,
    script: &StoreScript,
    target: &Target,
) -> Result<(), String> {
    if !costs_credits(quote) || approval::always_allowed(&me.username) {
        return Ok(());
    }
    let _asking = match context.asking.try_lock() {
        Ok(asking) => asking,
        Err(TryLockError::Poisoned(asking)) => asking.into_inner(),
        Err(TryLockError::WouldBlock) => {
            return Err(
                "The user is still being asked to approve another script. Wait for that answer first."
                    .into(),
            );
        }
    };
    let ask = Ask {
        script: script.title.clone(),
        client: format!("client {} ({})", target.client.pid, target.client.title),
        price: quote.price,
        fee: quote.fee,
        minutes_per_month: me.minutes_per_month,
        microcredits: me.microcredits,
    };
    match approval::ask(&ask, || context.closing.load(Ordering::Relaxed))? {
        Reply::Answered(Answer { run: true, always }) => {
            if always && let Err(error) = approval::allow_always(&me.username, true) {
                eprintln!("Couldn't remember not to ask again: {error}");
            }
            Ok(())
        }
        Reply::Answered(_) => Err(format!(
            "The user declined to spend CREDIT on {}. Nothing was started. Don't try again unless they ask for it.",
            script.title
        )),
        Reply::Unanswered => Err(format!(
            "The user didn't answer the approval window for {} in time, so nothing was started. Ask them before trying again.",
            script.title
        )),
    }
}

fn free(context: &Context, settings: &Settings, pid: u32) -> Result<Target, String> {
    if let Some(run) = context.runs.running_on(pid) {
        return Err(format!(
            "Run {} is still running on client {pid}. Stop it first.",
            run.id
        ));
    }
    let target = loaded(settings, pid)?;
    if let Some(bot) = &target.client.foreign_bot {
        return Err(format!("Another bot ({bot}) is loaded in this client."));
    }
    if crate::script::client_held(&target) {
        return Err(
            "Another script is running on this client, from the loader or another agent. Stop it first."
                .into(),
        );
    }
    Ok(target)
}

pub fn run(context: &Context, args: &Value) -> Result<String, String> {
    let pid = pid(args)?;
    let id = required(args, "script")?;
    let given = given_settings(args)?;
    let waiting = wait(args, RUN_WAIT)?;
    let api = context.signed_in()?;
    let saved = saved();
    let settings = &saved.settings;
    let target = free(context, settings, pid)?;

    let script = find(api, id)?;
    let manifest = manifest(api, &script)?;
    let (values, notes) = values(&manifest, &given, &saved_layouts(), |items| {
        layouts::describe(&target, settings, items)
    })?;
    let bundled = Path::new(&settings.helper);
    let session::Quoted {
        me,
        quote,
        injector: pinned,
    } = session::quote(api, bundled, &script.id).map_err(|e| e.to_string())?;
    if me.api_version > API_VERSION {
        return Err("The loader has to be updated before it can run store scripts.".into());
    }
    if let Some(why) = session::start_block(&script, &quote, me.microcredits) {
        return Err(format!("Couldn't start {}: {why}", script.title));
    }
    let pinned = pinned?;
    if !pinned.is_bundled()
        && backend::proxy(&target, settings)?.state != proxy_state::OFF
        && crate::app::loses_proxy(&target, settings, &pinned)
    {
        return Err(format!(
            "{} runs on an older client release that can't use this client's proxy, so its connections would go out on the user's own IP. The user can start it from the loader if they accept that.",
            script.title
        ));
    }

    approve(context, &me, &quote, &script, &target)?;
    let target = free(context, settings, pid)?;

    let swap_back = {
        let (target, settings) = (target.clone(), settings.clone());
        move || backend::load(&target, &settings).map(drop)
    };
    let started = session::prepare(
        api,
        &script,
        None,
        &session::Start {
            injector: &pinned,
            bundled,
            swap_agent: &|pinned| crate::app::swap_agent(&target, settings, pinned),
        },
    )
    .and_then(|prepared| {
        if dearer(&prepared.session, &quote) {
            let _ = api.end_session(&prepared.session.session_id);
            return Err(format!(
                "{} costs more than it did a moment ago, so it was stopped before it ran. Run it again for the new price.",
                script.title
            ));
        }
        context.runs.start_store(runs::StoreStart {
            title: &script.title,
            api,
            host: &host(&saved, api.config()),
            prepared,
            target: &target,
            settings,
            launch: &Launch::with(values),
            form: manifest.settings.as_ref(),
            swap_back: Box::new(swap_back.clone()),
        })
    });
    let run = match started {
        Ok(run) => run,
        Err(error) if pinned.is_bundled() => return Err(error),
        Err(error) => {
            return Err(match swap_back() {
                Ok(()) => error,
                Err(loading) => format!(
                    "{error} The current agent couldn't be loaded back either, so call load_agent: {loading}"
                ),
            });
        }
    };
    Ok(notes
        .into_iter()
        .chain([first_page(&run, waiting)])
        .collect::<Vec<_>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Manifest {
        Manifest::parse(json!({ "settings": { "fields": [
            { "id": "eat_at", "kind": "number", "min": 10, "max": 90, "default": 50 },
            { "id": "ore", "kind": "choice", "options": ["Iron", "Coal"], "default": "Iron" },
            { "id": "bank", "kind": "check", "default": true },
            { "id": "keep", "kind": "list", "items": [
                { "id": "gems", "label": "Gems", "default": true },
                { "id": "clues", "label": "Clues" }
            ] },
            { "id": "gear", "kind": "equipment", "label": "Gear" }
        ] } }))
        .unwrap()
    }

    fn layouts() -> Layouts {
        let mut layouts = Layouts::default();
        layouts.equipment.push(layouts::Equipment {
            name: "Mining".into(),
            ..Default::default()
        });
        layouts
    }

    fn filled(given: Value) -> Result<Value, String> {
        let Value::Object(given) = given else {
            panic!("settings are an object");
        };
        values(&manifest(), &given, &layouts(), |_| Ok(Known::new())).map(|(values, _)| values)
    }

    #[test]
    fn a_run_takes_the_defaults_and_only_the_changes_it_is_given() {
        let plain = filled(json!({})).unwrap();
        assert_eq!(plain["eat_at"], 50);
        assert_eq!(plain["ore"], "Iron");
        assert_eq!(plain["keep"], json!({ "gems": true, "clues": false }));
        assert!(plain["gear"].is_null());

        let changed =
            filled(json!({ "ore": "Coal", "keep": { "clues": true }, "gear": "Mining" })).unwrap();
        assert_eq!(changed["eat_at"], 50);
        assert_eq!(changed["ore"], "Coal");
        assert_eq!(changed["keep"], json!({ "gems": true, "clues": true }));
        assert!(changed["gear"].is_object());
    }

    #[test]
    fn settings_the_script_would_not_take_stop_the_run() {
        for (given, named) in [
            (json!({ "eat": 40 }), "no setting \"eat\""),
            (json!({ "eat_at": 95 }), "\"eat_at\" doesn't accept 95"),
            (json!({ "ore": "Gold" }), "\"ore\" doesn't accept"),
            (json!({ "bank": "yes" }), "\"bank\" doesn't accept"),
            (
                json!({ "keep": { "junk": true } }),
                "\"keep\" doesn't accept",
            ),
            (
                json!({ "gear": "Fishing" }),
                "name of a saved equipment layout",
            ),
        ] {
            let error = filled(given).unwrap_err();
            assert!(error.contains(named), "{error}");
        }
    }

    #[test]
    fn a_script_without_settings_takes_none() {
        let none = Manifest::default();
        let run = |given: &Map<String, Value>| {
            values(&none, given, &layouts(), |_| Ok(Known::new())).map(|(values, _)| values)
        };
        assert_eq!(run(&Map::new()).unwrap(), json!({}));
        assert!(run(&Map::from_iter([("a".to_owned(), json!(1))])).is_err());
    }

    fn quote(price: i64, fee: i64) -> Quote {
        Quote {
            price,
            rank: 0,
            fee,
            required: 0,
            injector: None,
        }
    }

    #[test]
    fn anything_that_costs_credits_asks() {
        assert!(!costs_credits(&quote(0, 0)));
        assert!(costs_credits(&quote(180_000, 0)));
        assert!(costs_credits(&quote(0, 3_000_000)));
    }

    #[test]
    fn a_session_dearer_than_what_was_approved_is_caught() {
        let session = |price: i64, fee: i64| StartedSession {
            session_id: "s1".into(),
            revision: 4,
            injector: String::new(),
            price,
            entry: String::new(),
            files: Vec::new(),
            key: None,
            heartbeat_seconds: 60,
            rank: 0,
            fee,
        };
        let approved = quote(180_000, 0);
        assert!(!dearer(&session(180_000, 0), &approved));
        assert!(!dearer(&session(120_000, 0), &approved));
        assert!(dearer(&session(180_001, 0), &approved));
        assert!(dearer(&session(180_000, 3_000_000), &approved));
    }
}
