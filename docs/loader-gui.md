# loader (`src/loader`)

The desktop app (GPUI with gpui-component, through `gpui-kit`). It never touches the client itself: a new capability goes into the injector (and usually the agent) first, then gets surfaced here. Releases, signing and the installer are in [releases.md](releases.md).

## Map

| Path | Holds |
| --- | --- |
| `app.rs` | `LoaderApp`: state, events, jobs, run/session logic, `work`, `tick`, `save`/`on_exit` |
| `app/chrome.rs`, `app/nav.rs` | Window, wake loop, sidebar tree, page dispatch, overlay dialogs; which page belongs to which client, page repair |
| `app/*.rs` | One module per page; `shared.rs` holds what several use; `snapshots.rs` renders pages offscreen (test only) |
| `ui/` | Theme and shared widgets |
| `storage.rs`, `wake.rs` | `app.ron` store; `Wake`, which background threads use to wake the window |
| `script.rs` | Script process, stdio, pause/stop; `Host` answers PIN, lamp and HTTP off the UI |
| `session.rs`, `store.rs`, `injectors.rs` | Store run start and the heartbeat thread; the `Store` model; pinned injectors |
| `api/` | Endpoints, PKCE + keyring, the blocking `Api`, `API_VERSION` |
| `queue.rs` | Queue model and its pure rules; the page and runner are `app/queue_page.rs` |
| `update.rs`, `update/` | Signed manifest, Linux archive, Windows MSI |
| `backend/` | `Settings` and the platform facade: `native.rs` (Windows, the `injector` lib), `wine.rs` (Linux helper) |
| `mcp.rs`, `mcp/`, `workspace.rs`, `agent_runs.rs`, `approval.rs` | `loader mcp` ([mcp.md](mcp.md)), the run records the window reads and the window that approves spending credits |
| `earnings.rs`, `app/loot_page.rs` | The loot tracker on a run's `running/` page: pricing a run's `LOOT` report ([injector-and-sandbox.md](injector-and-sandbox.md)) |
| `app/outline.rs` | The outline of the widget selected in the widget inspector |
| `log_view.rs`, `vars.rs`, `script_log.rs`, `inventory.rs`, `widgets.rs`, `packets.rs` | Development inspectors |
| `fake_api.rs`, `flow_tests.rs` | Test API and flow tests |

## Threads and frame independence

- The window draws no frames while minimised or on a hidden workspace, so nothing billing-critical runs in `tick`, and nothing a run depends on waits for a frame.
- `LoaderApp::work` (events, script events and their notifications, queues, xp, the widget outline, the inbox, the 30 s autosave) runs on every wake of the wake loop, drawn or not, and again at the start of every render, so a click acts on the next frame. `LoaderApp::tick` adds the inspector polls and loot-tracker prices, which only matter on screen, so they run only when the window draws. Threads call `Wake::wake` or `wake_after`; the wake loop keeps only the earliest deadline, and every pass asks again for what it still needs.
- Anything that redraws the window also redraws the trackers, hovering included, so their rates divide by the run's clock in whole seconds and hold still between seconds.
- Each store run has its own thread (`session::keep`): heartbeat every `heartbeat_seconds` (clamped 10 to 120), stats from `report_stats`, stop when the server ends the session or after `GIVE_UP_AFTER` (4 min) without a successful beat, before the server's 5 min timeout.
- PIN, lamp and `http_request` are answered on the script's output thread, since a script blocks until answered. Nothing a script asks for waits for the window.
- All `Api` calls block and run on `api_job` threads.
- Pausing a store script does not pause billing.
- Sign-out (button or server-revoked), exit and logging in as another user run `LoaderApp::stop_all` first: stop scripts and end sessions within 3 s; the server's sweep covers the rest.

## Sign-in and storage

- Discord via Supabase, PKCE; listener on `127.0.0.1:5217`, redirect URL `http://localhost:5217/`. Login times out after 5 min.
- **Log in as a user** (settings `admin/`, shown only to administrators): `POST /launcher/admin/impersonate` returns the user's session, which replaces the administrator's like a sign-in, keyring included, so `loader mcp` follows and the administrator returns by signing out. The swap happens only once the API answers, after `stop_all`, so the old account's sessions end under its own token. It is refused while a store start or its dialogs are pending.
- Keyring service `volcren-loader`: `refresh-token` (shared with `loader mcp`) and `accounts-key` (AES-256-GCM key for `accounts.bin`, `proxies.bin` and run records). Never in `app.ron`.
- `app.ron` keeps the folder (app id `Loader`) and RON map format eframe used and keeps keys it doesn't know, so existing installs keep their data. Written every 30 s and on exit, through a temporary file and a rename.
- `accounts.bin` is `nonce || ciphertext || tag`. If it can't be opened (no keyring, wrong key) the page refuses to save so it isn't overwritten. Only `hash_name` of the account name is kept, normalised like the client.
- `layouts`: if unreadable (written by a newer loader) it is copied to `layouts-unreadable-<unix>.ron` and never saved over. Two open loaders still overwrite each other's storage.
- Endpoints compiled from `src/loader/config.json`; `API_URL`, `SUPABASE_URL`, `SUPABASE_ANON_KEY`, `SITE_URL`, `PRICES_URL` override at run time.

## Store runs and billing

- The API counts microcredits (1,000,000 per credit); `price` is microcredits per hour. The server tells a loader below its `API_VERSION` to update.
- A run asks `GET /launcher/scripts/:id/quote` first: only the server knows author/grantee/tester pricing and the account's open sessions. The quote carries the current balance. A quoted fee means another session is open; the loader confirms before starting.
- The listing's `can_access` decides whether Run is enabled; the server's `min_balance_minutes` decides; the loader only words the refusal.
- Restart never starts a script: it opens a configuring run, even for a script without settings, filled with the values the old run had. For a store script it first ends the old session again (idempotent), so the quote Start asks for doesn't count it, and re-reads the listing and, unless cached, the manifest. The old run closes only once the new one starts, so cancelling keeps its log, and Start prompts when the price changed since the old run.
- Store files are AES-256-GCM encrypted, downloaded on every start, never written to disk and sent to the injector over stdin (`MODULES`). The revision cache folder is empty and only anchors relative `require`.
- Community scripts: the warning's acceptance is stored per script and revision (`Confirmed`). `session::prepare` refuses a session whose started revision isn't the confirmed one, so a revision published after the warning never runs unseen. Its "View code" button, for tester+, opens the website's code tab at that same revision, not at the live one.
- One script per client, enforced across processes by a lock file ([mcp.md](mcp.md)). A store start in progress holds its client.
- Store scripts run on the injector's built-in SDK; the settings' SDK folder never reaches a paid run.
- **Pinned injectors.** Each live revision names the client release it runs on (`database/CLAUDE.md`). The quote resolves it before anything is billed (`injectors::pinned`): this loader's own release is the bundled `injector.exe`; any other is downloaded once to `<cache>/injectors/<version>/` and used only if its signature is by an update key and its trusted comment is exactly that version, so one release's file can't stand in for another's. A quote without an injector is refused.
- **Agent swaps.** An injector only speaks to its own agent, so `session::prepare` loads the pinned injector's agent first when the client has another, and again if the started session names a different release than the quote. It then waits for that agent's offset scan (`backend::wait_for_agent`), before the session starts and through the pinned injector, since a script started earlier reads no game state and takes a logged-in client for a logged-out one. While an older agent is loaded, the loader's own reads of the client fail with the protocol mismatch; that is accepted. When a pinned run ends outside a queue, or a queue ends, the loader loads its own agent back. A queue's logout runs on the last entry's injector.

## Update flow

- Fetches `latest.signed.json` and verifies the signature before parsing. Prompts when its `build` is newer; build 0 never prompts.
- Installs by itself unless a run is active, starting or in a dialog, or the loader was restarted with `--update-failed`, so a failure can't loop. Checks once per start.
- Never installs while another loader runs: each holds a share of `loader.lock`. Under a cargo `target/` dir it never installs.
- Linux: unpack into `<install>/.update/`, rename each file in `FILES` in with hard links for rollback, start the new loader after this one closes. Unwritable install dir falls back to browser download.
- Windows: MSI to `<data>/update/`, sha256 checked; the loader runs a copy of itself with `--finish-update`, which waits, runs `msiexec /passive` with the install's own mode and folder, and restarts the installed loader unelevated, with `--update-failed <msg>` on failure (declined UAC counts). Non-MSI installs get browser download.
- Every loader uses the `injector.exe` it detects over the saved path, so a saved path can't pair versions. A build under `target/` takes the newest of `target/x86_64-pc-windows-gnu/{its profile,fast,release,debug}`, so a `cargo fast-win` build is picked up on the next start.

## Navigation

- A scan never sets `busy`, which only disables the client and state-reading buttons while such a job runs.
- Signing in waits only for `GET /launcher/me`, never the script list. The sections fill in pages of `SCRIPT_PAGE` as they arrive; a new fetch bumps `Store::fetch` and pages from an older one are dropped. Restart and the queue check read the whole list in one request.
- Each client has its own inspectors: the one on screen lives in `LoaderApp::dev` and the others are parked by pid, so page code works on one set. Inspectors poll only for the client whose development page was opened last, so a capture keeps going while other pages are open.
- `antiban/` changes are pushed at once to every running run, on top of the config that run was last sent, so break edits not yet sent with Update stay unsent. A task id the injector doesn't know is kept, not refused, so a newer loader's list never drops the whole config.
- Transport types are per saved account; an account that isn't saved gets every type.
- A script with the `quests` category is listed under `quests/` and nowhere else, whatever its other categories (`store::Section`, the webapp's `sections.ts` has the same rule). Only the section opened last lists its scripts in the sidebar, so a long quest list never takes rows from `scripts/`; a sidebar search lists the matches of both as one scrolling window.
- The sidebar's script entries take only the rows the rest of the tree leaves (`app/script_list.rs`), so `settings/` stays in view, but never fewer than `MIN_SCRIPTS`: in a shorter window the whole sidebar scrolls instead, and the list passes the wheel on to it at either end. A gpui-component scroll area takes the wheel in the capture phase, before anything inside it, so the list's rows listen in capture too (`widgets::wheel_before_scroll_areas`). Nested scroll areas chain: the inner one takes the wheel until its end, then the one around it does. The room is counted in rows, so every sidebar row must stay `theme::interact_height()` tall.

## Agent runs

- `loader mcp` appends each run to `<data>/agent-runs/<unix>-<process>-<run>.jsonl`. The window polls the folder every second and shows each record as a run of its client; its log, state, trackers, script counters and notifications work (the record carries the script's `counters` and `notify` lines). The window can't restart it, since only the agent's process owns the script, but it can stop, pause and resume it and push settings changes: it appends commands to `<record>.control` beside the record, and the agent's process applies them as it polls the script and writes a `paused` entry once a pause or resume took. The record's start entry carries the settings spec and the values the run started with, so the window's settings tab shows them.
- A record without an end is live while its client's lock is held (`script::client_held`); when the lock is free, the run is marked ended.
- On start the window skips records that ended before it opened. Records are deleted after 24 h without writes.
- A record started with `history: false` is shown only while live, so an agent's many short snippets don't fill the history. The file stays, since `run_output` points to it.
- A finished run's page moves on to the next run that starts on its client, wherever it was started (`follow_new_run`). `history: false` runs and the queue's log-out are passed over, or they would replace the results the user is reading.

## UI mechanisms

- GPUI keeps no hidden widget state: text inputs are entities, scroll positions handles. Pages keep them in `Ui` structs; the model the logic reads stays the source of truth, and inputs are pushed from it when they aren't focused.
- Overlay dialogs are absolutely positioned elements over a backdrop, not windows.
- Key events only travel the path to the focused element and the window root usually has focus, so page shortcuts use `cx.observe_keystrokes` gated on the page being active. The Editor takes focus when nothing inside a page has it, so its shortcuts reach it.
- Text sizes and row heights are functions in `ui/theme.rs` because `theme::fit` switches them to a compact set in a small window. Anything that keeps a measurement between renders must also keep the text size it was made with, as the log's wrapping and the Editor's metrics do.
- `widgets::text_width` measures with the current UI font, not `window.text_style()`, which is GPUI's default outside layout.
- Icons are Nerd Font glyphs and must be drawn in `theme::MONO`: GPUI's DirectWrite builds the fallback chain from installed fonts only, so on Windows a glyph in another font shows as a box.
- The output panel is a `uniform_list` of wrapped rows; an append wraps only the new entries (`Log::appended` tells an append from a rebuild because a rebuild raises `revision` by more than the entries added). Tabs are capped by `backend::LOG_LINES` and trimmed a quarter at a time.
- The tag filter and Timestamps toggle read the SDK `Log` prefix `[hh:mm:ss:mmm][tag]:`, which the website's report page also parses: a change to it updates `sdk/luau/modules/log.luau`, the loader and `webapp/src/lib/log.ts` together. Pipe and reports always keep the timestamps.
- GPUI has no selectable text, so the log view selects by itself: a selection is two (entry, byte) spots, and rows hit-test by shaping only the row under the pointer.
- gpui-component scrolls a scrollable menu to its checked item when it opens, which leaves a menu that already fits scrolled with a scrollbar, so dropdowns scroll only past `MENU_SCROLLS_PAST` items.
- The Editor's text element (`app/editor/code.rs`) is the loader's own, because gpui-component's `Editor` keeps its folds private and its gutter can't select a line. It draws the rows it is given and reports cursor moves and fold clicks back, so a fold opens when the cursor enters it.
- The terminal paints its grid in one canvas, every glyph forced to the cell width; text arrives through an input handler so IME and dead keys work.
- Offscreen snapshots: `SNAPSHOT_DIR=<dir> [SNAPSHOT_ONLY=<prefix,…>] [SNAPSHOT_SIZE=900x640] cargo test -p loader app::snapshots::pages -- --ignored` renders each page state in the pages' `snapshots()` to a PNG with GPUI's headless renderer, with no window, client or API. Windows has no headless renderer.

## Scripts and settings

- Each script runs as its own `injector run` process, so a crash can't take the app down. On Windows any console program the loader starts must use `backend::no_window`, or each opens a terminal.
- The lines the loader writes before and after the script are the injector's `run` protocol ([injector-and-sandbox.md](injector-and-sandbox.md)). `ACCOUNTS` is pushed again whenever the saved accounts change; `PAUSE` goes only to a run that printed `PAUSABLE`.
- Settings come from the script's `manifest.json`: the store's live revision through `GET /launcher/scripts/:id/manifest`, cached by script and revision, or the file beside an editor script. A script with settings opens a **configuring** run (no process, no session) whose Start quotes, starts the session and launches it, so nothing is billed while the form is open. Values are remembered per script title; layouts resolve to their contents when Start is pressed.
- Every load runs `injector.exe load`, on Windows too, and the outdated check compares clients against `injector.exe agent-version`. Under Wine the long-lived `serve` processes are restarted when `injector.exe` changes on disk, or a rebuilt injector would keep loading the old agent.
- `injector load` returns after 5 seconds even if the agent is still scanning, so the loader then follows the scan in the background until it can log how it ended. An agent that was unloaded or replaced meanwhile, as a store start does, ends that wait without a message.

## Loot tables

- Rows are keyed by item name, not id: the wiki lists drops by name, and one item has many ids (noted forms, variants).
- The wiki's bucket API cuts any `limit` above 5000 to 5000 without an error, so queries page until one comes back short, up to `MAX_PAGES`. An NPC id with no page, or a page with no drop lines, fails the table.
- Every section of a page is merged in: the wiki copies shared drop tables into each page's lines, and a monster with a drop table of its own has a page of its own. Noted drops carry the plain item name, so they share the item's row.
- `Drop Value` in `drop_json` is the per-item high-alchemy value, used when the item has no recent trades or the price API can't be reached.
- Nothing refreshes by itself: the form fetches only when the cache file is missing or the user presses Update, and a failed update keeps the old table. Picks are saved on Start like any grid, so price changes only reach new rows.
- `loader mcp`'s `run_luau` has no form, so it reads the cache or fetches, and sends `{}` for a table that fails, saying so in its answer.

## HTTP whitelist

- At most `MAX_HTTP_IN_FLIGHT` requests across all scripts; beyond that the answer is an error.
- Built-in hosts: those of `api_url`, `supabase_url`, `site_url`, `prices_url`, and `PLUGIN_HOSTS` for our side-loaded plugins, whose requests go through the same list ([plugins.md](plugins.md)). User entries live in `app.ron`, out of scripts' reach. `*.example.com` matches subdomains only.
- Redirects are followed by hand (max 5), each host checked; `Authorization`/`Cookie`/`Proxy-Authorization` are dropped on a host change or https-to-http.

## Feedback

- `GET /launcher/sessions` (last 24 h), `POST .../:id/score` (one per script per account), `POST .../:id/report` (bug report or feature request about the script or the SDK; one of each per session, sending again replaces it, or adds to its conversation once it has replies, and the form says which), `POST /launcher/reports` (the client entry, which carries no run). The loader never files a run report about the client: client reports go through the client entry, and testers move a run report to the client on the website.
- A store run's overview offers the rating as soon as the server calls the session `scorable`, running or ended. The server's charged minutes decide, not the loader's clock, which only holds back the asking until the 60th minute has started. Runs of `loader mcp` don't offer it: their record carries no session.
- Only bug reports carry attachments: diagnostics and the run's log, game state and the settings it last sent (left out over 12 KiB), or for the client card diagnostics and the loader's log. Both also carry the agent log, as its own attachment: the run's client's, or every loaded client's for the client card. A run's agent log is read again when its record is sealed, so a report on an ended run keeps it after the client closes. Feature requests send only the description.
- A report's game state has no account names and no skill XP, only levels, so it can't identify the account through hiscores.
- Account names are scrubbed (`feedback::scrub`): every name seen during the run, in any case and separator, becomes `[account]`. The loader's log is scrubbed of every run's names and every saved account's.
- On store run end, before ending the session, a record is sealed to `<data>/runs/<session id>.bin` under the accounts key, so a report on an ended session can include its log. Pruned after 24 h, the server's window.

## Account house

- The House tab keeps only what can't be read from outside the house (`injector::house::PIECES`). Scripts read the Nexus and town from varbits themselves. The jewellery box's tier is picked there (`BoxTier`) and saved as `box`, with `fancy_box` or `ornate_box` beside it for those tiers. The spellbook altar is picked there too (`Altar`), because a house has room for one, and saved as that altar's piece.
- "Read from client" runs `injector house <pid>` only after the client's account matches the entry's hash, and replaces the saved pieces only when the player is inside a house. It can't tell whose house it is.
- A run's own survey wins for that run and is never written back.

## Transports

- Upstream commit checked daily; the last 3 versions are kept under `<data>/transports/`. A version is used only when fully downloaded and parsed; a running script keeps its data. Rolling back ends at the bundled copy, and the daily check won't re-take a rolled-back commit.
- Upstream rows we know are wrong are fixed by `CORRECTIONS`, applied to every copy, so the bundled files stay as upstream had them. A correction can move a destination, add varbit tests, or add a copy of the row under another name with its own tests (the Varrock tablet lands at the Grand Exchange when the account's default says so). A row whose end is on a tile nobody can stand on goes in `MISPLACED`: the planner drops a shortcut that starts on a blocked tile, so it would only be used in the other direction. A file upstream can't be trusted with at all goes in `BUNDLED_ONLY`.
- `GUARDS` adds a gated `Talk-to <npc> <id>` row for each NPC that guards an open way in, since upstream has none; the injector treats them as gates, not links ([transports.md](../sdk/luau/docs/transports.md)).
- `DARK_ENTRANCES` adds `LIGHT_SOURCE=1` to rows into dark areas, or `SAFE_LIGHT=1` (no naked flame) for the Lumbridge Swamp Caves. Not covered, for want of known rows: the Abandoned Mine, Sophanem Dungeon, Temple of Ikov, Kruk's Dungeon, the Mole Hole and fairy ring AJQ.

## Layouts

- Layouts are shared by every script, stored under `global_layouts`. Loaders before that kept them per script title under `layouts`, which is left in place. When `global_layouts` doesn't exist yet, the per-script layouts are merged once: identical layouts of one kind and name become one, and every script's version of a name that differs anywhere becomes `<name> (<script title>)`, for every kind in that script, so a chosen name in its remembered values and queue tasks can be followed without knowing which field holds it.
- Only items read from a client go into a layout. Item families from `injector item-families` give dose settings and `variants`, so degradable items still match after their id changes.
- A form's `required` items and `locked` prayers are fitted into every layout and the value sent. An inventory layout with no room is unusable and sends null.
- The secondary ammo slot is always shown, since a layout can't know about a bolt pouch or quiver; the SDK ignores it without one.

## Inbox

- `inbox/` shows the account's messages from the team (`GET /launcher/messages`, `database/CLAUDE.md`). It polls at sign-in and every 5 minutes from `work`. A message that arrives between polls is logged, and one that brings CREDIT refreshes the balance.
- Opening the page marks read only up to the newest activity it shows (`POST /launcher/messages/read`), which clears the badge on the website too. A message is marked new by its activity, so a team answer to one already read is new again and is logged as a reply; messages unread when they arrived stay marked new until sign-out.
- A conversation that isn't closed has a reply box (`POST /launcher/messages/:id/replies`); sending one fetches the inbox again at once.
- The same poll returns how many of the account's reports have something new (`unread_reports`). Their badge opens `/reports/unread` on the website, where conversations are read and written; the loader can't mark them read, so it polls again shortly after the click.

## Notifications

### VOLCREN Discord announcements

- On by default and anonymous (`discord` in the notifications settings: `Anonymous`, `Named` or `Off`; `discord_levels` and `discord_drops` pick what is sent). Unless off, a store run's level-ups and script drops are also posted to `POST /launcher/sessions/:id/achievements` with `named` set by the choice (anonymous posts go out at once, named ones within the hour), whatever the user's webhook URLs and filters say. Agent runs and the queue's log-out run never announce.
- Only what the live revision's manifest lists under `announcements` is posted: level-ups in its `skills`, and drops whose item id is in its `drops` or `uniques`. The manifest is the one cached for the session's revision; a run whose revision doesn't match the cache announces nothing. A drop needs the item id from `Notify.drop`, which revisions pinned to releases before it don't send.
- The request carries only the session, the skill and level or the item id and quantity. The server checks them, names and values the drop, picks the thresholds and writes the message, so nothing a script or the loader says reaches the channel as text, and no account name or hash is ever sent.
- A refusal (422) is normal, such as a level below the server's threshold, and is dropped silently. Any other failure is a warning in the run's log once per run.

### Webhooks

- The loader posts to the user's webhook itself, from one thread, so a slow webhook never holds up the window or a run. At most 50 wait; past that one is dropped and logged. A 429 waits for Discord's `retry_after` (at most 60 s, 3 times); any other failure drops the message.
- The URLs are kept in `app.ron` and never pass through the whitelist: putting a webhook's host on it would let every script post to any webhook on that host. Scripts reach the user's channels only through `NOTIFY` lines, and the loader decides what is sent. The URLs are never logged.
- The window's own runs and MCP runs notify, through the window's notifier, which `loader mcp` doesn't have: not the queue's log-out run or runs the user stopped. MCP runs announce nothing to the Discord, since the window doesn't know their store session. A read whose account hash differs from the run's last one sends no level-up, so switching accounts can't look like one.
- Script notifications are capped at `SCRIPT_LIMIT` per run per minute, counting only those the user's filters would send. Texts go through `feedback::scrub` and are escaped as Discord markdown with `allowed_mentions` empty, so nothing a script sends can ping or format.
- The account label is never the real name, and a hash is cut to 12 characters: the full hash would let anyone match it to a name.

## Proxies

- Saved in `proxies.bin`, sealed like `accounts.bin` with its own AAD, since it holds passwords. If it can't be opened the section refuses to save. A proxy a client uses can't be deleted.
- A client's choice is kept in memory by pid only, since pids change each launch. The agent keeps applying it after the loader exits.
- The setting is written before every load. A pinned release's agent replaces this one for a run, so the quote asks that release's `injector.exe proxy-version`; a release without proxy support gets a warning before it starts. The loader loads its own agent back when the run ends, which shuts down the connections made meanwhile.

## Development inspectors

- The inventory inspector blocks on an agent event instead of polling and on Linux uses its own helper lane (`Lane::Events`).
- Script names are downloaded on demand from RuneLite's `cs2-scripts` zip and kept in memory only (the cache has only hashes).
- Packet layouts come from the agent and fall back to `packet_defs.tsv`; shipped names apply by opcode only while all packet sizes match.
- Icons are drawn by a loaded client and cached in `icons.bin`, so layouts show icons with no client loaded.

## Queue

- A queue is a list of store scripts whose live revision is queueable, each with its own settings, an optional goal (a counter the manifest names) and minimum/maximum minutes.
- **One queue per client**, several clients at once. Each entry is an ordinary store run with its own session, and the next starts only after the previous session has ended, so an entry never pays the extra-session fee for its predecessor.
- **Start** checks every entry once and shows one confirmation with each price and the most it can cost. Each entry is checked again just before it starts: not queueable any more, settings spec changed, unreviewed community revision or a new price is a **change**, handled by the queue's skip/stop option. Too few credits or a failed start always stops it.
- **Ending an entry**: the maximum time, or the goal (and the minimum time) reached, or the minimum alone without a goal. The loader sends `FINISH`, and kills the script after the manifest's `finish_grace_minutes`, which counts as failed.
- **Exits**: done and blocked move on; failed ends the queue with its when-finished step; stopped by the user ends it at once.
- **Breaks**: an entry's last `BREAKS` plan is passed to the next as `RESUME`, minus the time since it was reported, so a long queue breaks like one long run.
- **Routine tasks** are entries with an interval that run between queued tasks, never interrupting one. Whenever any task ends, the routines whose interval has passed since they last ended are due, and one is picked at random; this repeats until none is due, then the next queued task starts. Each routine runs at most once between two queued tasks, so short intervals can't starve the queue. The queue's options decide whether routines are first due at the start or after one interval, and whether due routines run once more after the last queued task. They end, fail and are billed like queued tasks.
- The queue page's own sidebar docks only above `QUEUE_SIDEBAR_MIN_WINDOW`, wider than the explorer's breakpoint, so it collapses into a drawer first.
- **Share codes** (`queue_share.rs`) are self-contained: `VQ1:` and the queued tasks, the routine tasks or both, with their options, as deflated JSON in URL-safe base64, so friends trade them without a server. Settings and the layouts they pick come along only in a "with settings" code; script ids, never prices or quotes, so Start still checks everything. A pasted code is untrusted: it is size-capped before and after inflating and validated against the queue's limits. Its scripts are then looked up and every task's settings are passed through the script's current form, so fields that no longer exist are dropped, values that don't fit fall back to defaults, and fields the code didn't set are named in the paste prompt. Pasted layouts merge like the migration: a different layout under a name already used becomes `<name> (shared)`.

## Platform gotchas

- The loader depends on the `injector` crate, so its non-Windows stubs must keep compiling.
- Linux: anything Win32 goes through `injector.exe serve` per Wine prefix (JSON lines, `HELPER_TIMEOUT`). A helper answers one request at a time, so frame-waiting requests use `Lane::Frames` and blocking event waits `Lane::Events`.
- File dialogs go through GPUI's `prompt_for_new_path` and `prompt_for_paths` and finish in a spawned task. A blocking dialog opened in a click listener runs a nested Windows message loop while the app is borrowed; GPUI's window procedure borrows it again, panics, and the panic aborts the loader.
