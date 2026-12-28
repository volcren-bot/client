# injector (`src/injector`)

Library and CLI for everything outside the client: find clients, inject the agent, read what it publishes, send input, run Luau scripts. Script-facing globals are documented in `sdk/luau/docs/host.md`; this doc covers the Rust side.

- Real code only on Windows. Elsewhere `sandbox.rs`'s `offline` module stubs every call, so the loader builds natively. On Linux the real work is `injector.exe` under Wine. The native binary is shipped only as the release's `checker` (see `check`), and lets the loader's tests run Luau with no client.
- **The agent is embedded.** With the `agent` feature (default on) and a Windows target, `build.rs` runs a nested `cargo build -p agent` with the outer profile into `target/embedded-agent` (the outer build holds the lock on `target`), and `main.rs` `include_bytes!`s it, so `injector.exe` can only load the agent it was built with. Stable Cargo can't depend on a built cdylib. The loader links the library without the feature, so the Windows loader's MSVC build never needs the MinGW agent and always injects through `injector.exe load`.
- Pure logic (`async_input`, `nav`, `prices`, `bank_pin`, `devtools`, `form`, `http`, `antiban`, `ledger`, `item_catalog`) stays free of Win32 so it is tested natively; Win32 lives in `win.rs`.

## Map

| File | Holds |
| --- | --- |
| `lib.rs` | Public API, data types, `HOST_API`, re-exports of `src/decode` |
| `win.rs` | All Win32: clients, inject/unload, shared memory, sessions, worker and cache reads, overlays |
| `sandbox.rs` | Luau runtime, every global, `require`, callbacks, `offline` stubs |
| `main.rs`, `check.rs` | CLI, the `run` protocol with the loader; `injector check` |
| `input.rs`, `wind_mouse.rs`, `us_keys.rs` | Synthetic input, WindMouse paths, the `act` driver |
| `async_input.rs`, `input_jobs.rs` | Per-run input `Worker`, `Pace`, held button/key tracking |
| `collision.rs`, `pathfinding.rs`, `scene_collision.rs`, `scene_graph.rs` | Cache and live collision, `find_path`, the game's walk router, `scene_route` |
| `nav.rs`, `landmass.rs`, `transports.rs` | `nav_plan`, landmasses and `world_route`, transport rows |
| `sea.rs` | `sea_route`: routes for a boat's hull across open sea; `sea_room`: how much open water is around a tile |
| `form.rs`, `manifest.rs`, `account.rs`, `http.rs`, `prices.rs`, `antiban.rs` | Lines and formats shared with the loader |
| `bank_pin.rs`, `bank_pin_overlay.rs`, `lamp.rs`, `house.rs` | PIN entry and its cover, lamp skills, house pieces |
| `loot_tracker.rs`, `ledger.rs`, `item_catalog.rs` | What a run earned and spent: the thread that reads the client, the pure bookkeeping, which item ids are the same thing |
| `debug_shapes.rs`, `devtools.rs` | A run's world drawings; the Development tab's overlays |

## Mechanisms and why

- **Session cache** (`win.rs`, `SESSION_TTL`): per-pid handles, mappings, events and request mutexes, so frequent reads don't remap. Dropped by `forget(pid)` on load/unload, protocol mismatch or request timeout. `load` reads the header without the session so the process never holds the old agent's mappings across a reload.
- **Worker reads** ([ipc-protocol.md](ipc-protocol.md)): in-process is ~25x faster (`npcs` ~0.09 ms vs 2.4 ms). The first call after an agent reload may fall back. Menu reads, model reads and `locs` have no fallback. Remote decoders minimise syscalls: one read per object (`decode::memory::Snapshot`), one table open for many lookups (`ipc::read::Table`).
- **Cache reads** (`DiskCache`): the injector reads the client's disk cache itself, never through the agent, keeping per client the reference tables, recent groups and every item name. An archive listed but not yet written counts as absent, and a listing's fingerprint covers the stored archives, so the world collision file is rebuilt when the cache fills in. Only item icons go through the agent (`CACHE_MESSAGE`), because the client draws them.
- **Finding the cache** (`decode::client_cache`, shared with the agent): the folder is wherever the client has `main_file_cache.dat2` open, taken from the system's handle list. Never probe handle values up to a limit: that missed the cache on some Windows machines. The per-process handle snapshot is no option either, since Wine doesn't implement it. Its errors reach the agent log and script output, which reports attach, so paths are shown without the user's profile folder.
- **NPC type models** (`npc_type_model`): built from the disk cache the way the client does (form via multi-NPC varbit or varp, models merged only when several, animation frame, scale) and projected around one ground height. Matches the client's own type models face for face; `bounding_box` is always false, as the client reports for type models.
- **Projection views** (`projection::Viewpoint`): a yaw turns the camera about its focal point; a zoom scales the projection zoom by `2^((requested - current) / 256)`, because the client sets its field of view to `2^(zoom / 256 + 7)` from the zoom varc. Both rest on the camera orbiting its focal point at a distance set by the pitch alone, which is why a view can't change the pitch.
- **World collision file**: stores closed-door bits; bump `WORLD_FORMAT` whenever the bits or format change, or stale files are reused.
- **Landmasses**: tiles above ground with no floor are excluded, or the open sky would join every landmass. Each map square keeps its landmasses as a list with one byte per tile, widened to a `u32` per tile only past 255 landmasses in a square: a `u32` per tile cost every run process 80 MB, and the jump when the map was built pushed a user's machine out of memory.
- **Other boats**: each boat is its own world view with its own map. `locs` and `npcs` read every world entity's view besides the player's own and place what is aboard on the main map through that boat's placement, so scripts can measure and route to it; a loc keeps its own map's tile as `map_x`/`map_y`, because the client's menu entries name it by that, and the model requests carry the view so the agent projects it through that boat's matrix.
- **Sea routes** (`sea.rs`): open sea is the cache's world collision with no flag at all (every shore has a ring of floor-blocked tiles), joined to the boat's tile, so inland lakes never count. The search runs on a box around both ends, widened twice before giving up, because some ports (Rellekka from the south) are reached only by a detour far outside the first box; scores each tile by its distance to land and checks the whole hull at each step's heading, because the bow reaches far ahead of the boat's tile; straightening then keeps legs only where the hull, each turn's swept angles and the search's margin from land all still fit. Ends where the hull fits at no heading are berths, where only water under the boat's tile is required, or no boat could leave or reach a dock. A goal the hull can't reach even in the widest box, such as a berth in a pocket narrower than the hull, ends the route at the closest reachable tile within `APPROACH` tiles of it, from where the gangplank is in range.
- **`nav.rs` underground**: dungeons (6400 tiles north) are folded onto four extra planes so one plan can cross surface and underground.
- **Scene edge**: the client doesn't fill the scene's outer rows, which read as open ground, so `scene_route` drops the 4 outermost tiles and fills past the scene from recent scenes and the cache's world collision.
- **Hollow objects** (`block_hollow_locs`): the client drops the collision of objects with definition opcode 74 (Lumbridge's open bank booths), but the server still blocks them. Every live collision read puts them back, with the client's bridge rule. Finding them lists every loc in the scene, so the result is kept for a tick per scene; a script checking many routes in a row would otherwise pay for that each time.
- **Blocking NPCs** (`BLOCKING_NPCS`): a few NPCs block movement on the server, but neither the client's collision nor the server's click routing knows them, so a click past one stops at it. Only `nav_plan` blocks their tiles (returned as `npc_blocks`); `scene_route` and `reach_route` keep modelling the server's route, which the walker checks its clicks against. Add an id when one is found blocking.
- **`reach_route`/`reach_tiles`**: for NPC, object and item options the client sends the target and the server walks the player, so these follow the server's reach rules (NPCs from beside, items from their tile, objects by shape) over `game_route`'s search. Loc block-access flags aren't read. The server routes over the whole 128-tile graph while the client's scene misses walls at its edge, so both read cache collision at and beyond `SCENE_EDGE`, except in instances.
- **Async input**: one `Worker` per run. Blocking input, `input_cancel` and live menu reads cancel first; cancel drops the queue, interrupts sleeps and returns only when idle, and releases held buttons/keys last-pressed-first. New input code must sleep through `Pace`, never `thread::sleep`, or cancel can't interrupt it.
- **DPI** (`input::DpiOf`): Windows rescales coordinates of messages posted from a thread of another DPI awareness than the window's. The client is per-monitor aware and the injector isn't, so at 125% every move landed 1.25x too far. Every post and every cursor or screen conversion must run in the client window's awareness.
- **Act** (`input::act`): blocking; cancels async input, arms the agent's job, then follows the spot the agent publishes each frame with WindMouse, aimed `ACT_LEAD_MS` ahead and switching to small pursuit moves within `ACT_PURSUIT_PX`. The agent presses; the injector releases after `hold` and cancels the job if it stops early.
- **Callbacks**: Luau is single-threaded, so callbacks run only inside `sleep`, `wait_item_change`, `wait_packet` and `wait_script`, which block on the watchers' events instead of a timer. A script that never sleeps runs no callbacks; a callback error surfaces from `sleep`. Watchers exist only while something wants them, filtered to the union of requested opcodes or script ids. The script ring fills at about 2000 runs a second, so the script watcher reads only after the agent signals a wanted run.
- **Packet names**: opcodes and payload offsets change with game updates, names don't. A name the agent didn't find is an error, so scripts check `packet_opcode` first.
- **`movement()`** reads the agent's `Movement` block, filled before each packet, so it is exact across ticks a busy script missed.
- **Entry swaps**: `menu` and `menu_shift` come from the agent already sorted with the client's plain or Shift swap rules, and the same snapshot carries both rule sets, so nothing reads the client's swap files. The client's closed list holds no submenu lines, so the injector places a promoted option (`entry_swaps::place_promoted`) from the subject's cache definition: an interface item's by the option's name, an NPC's or object's by the option's index, with conditional texts evaluated on the live varbit or varp.
- **Overlay layers**: `draw_batch`, `draw_rect`, `draw_line` and `draw_lines` take `layer = "world" | "ui"` (default world). The bank PIN cover is UI pixels.
- **World shapes** (`publish_world`): anything drawn on tiles is sent as world shapes, never as projected pixels, which would stay put while the camera moves and the script is busy. A run's `debug_shapes` go to `SCRIPT` only while `script_debugging()` is on; the `DEBUG` line republishes the last list, so the toggle hides and restores them while the script is busy.
- **Loot tracker** (`ledger.rs`): what a run earned and spent is the difference in everything the account holds, summed over every storage, so moves between storages cancel out and no script has to report anything. It compares states instead of adding up changes, so a missed change corrects itself.
  - A storage the client hasn't been sent yet (the bank until it opens) joins the baseline at its first opening. The bank arrives whole in one tick and a deposit always lands in a later one, so whatever changed after the opening tick is undone to get the baseline. Items put in a deposit box while the bank is unseen are held as deposited and settled when it opens. Items a script reports with `loot_banked` (a chest's "Bank-all") are held the same way: chests and reward windows differ too much to read each one, so the script that saw the items go reports them.
  - The client drops the bank's container when it closes, so a missing container means unchanged, never empty. The looting bag is the exception: an empty one has no container even while its window is open.
  - Potions and charged jewellery count in doses, so decanting and partial use come out right; notes count as the item and bank placeholders as nothing. `item_catalog.rs` derives this from the item definitions' names, so new items need no table.
  - Items in a gravestone or an unfinished Grand Exchange offer are reported as held, neither earned nor spent. Runes, bolts and quiver ammo in pouches, coffers and the potion storage are read from variables. Charges inside weapons aren't sent to the client, so charging one counts as spending at that moment.
  - The potion storage is a fixed varp per potion (`POTION_STORAGE`), taken from the client script that lists it (3750). Add a row when the game adds a potion, or storing that potion reads as spending it.
  - Switching account starts the count over; a hop or relogin doesn't, and nothing is read until the inventory has arrived again.

## Sandbox boundary

- Only `TABLE | STRING | MATH | BIT` are opened: no `os`, `io` or `debug`. `dofile` and `loadfile` are removed; `require` is the sandboxed one.
- Scripts never see a PIN: `bank_pin_enter` asks the loader by account-name hash (`PINREQ`) and clicks the keypad itself. Lamp skills use the same lookup (`LAMPREQ`).
- No network from the injector: `http_request` and `item_prices` write `HTTPREQ` lines and the loader enforces the user's whitelist. `http::Request::validate` limits the body to 1 MiB and the timeout to 1 to 60000 ms; the loader caps responses at 8 MiB.
- Untrusted input is validated: form specs, HTTP requests, every loader line (`form::parse_settings`, `manifest::Manifest::parse`, the PIN, lamp and HTTP replies), antiban configs (invalid ones dropped), skips, transports and settings lines (unparseable ones ignored). `report_stats` rejects negative experience.
- `run <pid>` exits at startup if the agent is missing or on another protocol, so scripts never see a nil connection. It also exits before the script starts if the cache or its item names can't be read: without them every name is nil, and scripts act on wrong facts, such as missing tools, instead of failing.
- Input must go through `input.rs`, which sets `ipc::input::SYNTHETIC`.

## `run` protocol (`main.rs::run_script`)

Usage: `injector run [--script <path>] [--sdk <dir>] [pid]`. Lines are `\u{1e}`-prefixed (each prefix lives beside its format: `form.rs`, `account.rs`, `http.rs`, `prices.rs`, `antiban.rs`, `transports.rs`); stdout entries end with `form::ENTRY_END` (`\0`).

- Header lines before the script, any order: `PINS` (enables PIN and lamp lookups), `HTTP`, `ANTIBAN`, `PRICES <url>`, `ACCOUNTS <json>` (per name hash: transport types off and house pieces), `DEBUG <0|1>`, `TRANSPORTS`, `SETTINGS <json>`, `RESUME <break plan>` (the previous queue entry's last `BREAKS` plan).
- Settings are fixed before the script starts. Without `SETTINGS`, `run` uses the defaults of `manifest.json` beside `--script`; an invalid manifest stops the run.
- Then optional `MODULES <len>` + JSON `{path: source}` (the decrypted store files, served from memory), then `SCRIPT <len>` + source. Without `SCRIPT`, all of stdin is the source (hand runs).
- After the script, stdin carries `ANTIBAN`, `PRICES`, `ACCOUNTS`, `DEBUG`, `SKIP`, `UPDATE` (`form_update()`), `FINISH` (`finish_requested()` turns true and stays true), `PAUSE <0|1>`; any other line answers the pending request. When stdin closes the run exits at once, so it never outlives its loader.
- **Pause** is cooperative: under Wine the loader's child is `start.exe`, and Windows has no signal to suspend it. A run prints `PAUSABLE` once it has read the script, and the loader sends `PAUSE` only to such a run, since an older injector would take the line as a reply. While paused, the Luau interrupt holds the script at its next instruction and the input worker before its next input; a host call already running finishes first. `time()` leaves out paused time.
- `report_notification` writes a `NOTIFY` line (`form::Notification`, validated on both sides); the loader alone decides whether it reaches the user's webhook. A drop's `id` is optional, since loaders read lines from injectors pinned to releases that don't send it; only a drop with one can be announced in the VOLCREN Discord.
- Every run publishes its loot report (`decode::run_loot::Report`) to the agent, at most once a second when the totals change and once more at its end. A run the loader started also writes it as `LOOT <json>` at the same pace; hand runs don't. It carries no prices: the agent asks the game, and the loader the price API, so the two can value a run differently. A price request from the injector would share the single reply channel with a script waiting for a PIN. The first releases with agent protocol 91 don't write the line, so a run pinned to one shows no loot in the loader.
- `report_exit("done" | "blocked", reason?)` writes `EXIT`. The loader treats a clean exit without one as done, and an error or a kill as failed.
- A script error goes to stderr as `FAILED <error>`, running to the end of stderr, and the loader shows only that. Stderr also carries the injector's progress lines, such as the landmass build, so a crash or an older injector without the line falls back to the last stderr lines, where those lines read as part of the failure.

## `require`

- `@volcren/<name>`: the SDK module, built in or read from `<dir>/modules/` with `--sdk` ([sdk.md](sdk.md)). Names are lowercase letters, digits and `_`. Cached by name, so every path to a module yields one table.
- `./x`, `../x`: relative to the requiring file; tries `x.luau`, `x.lua`, `x/init.luau`, from `MODULES` first, then disk. Only the script file and files it reached this way have a folder, so SDK modules and hand runs without `--script` can't require relative paths.
- Anything else is an error.

## `check`

`injector check [--sdk <dir>] <file.luau>...` is how the API decides whether a revision can run on this release: it compiles each file with the injector's own compiler and resolves every literal `require` with the run-time resolver against the given files only. `luau-analyze` isn't enough, because its alias resolution accepts paths the runtime refuses, such as `@volcren//anvil`. It prints `file(line,col): CompileError|RequireError: message`, the format the API parses, and exits 1 on any. Requires built at run time can't be checked.

## Cross-repo contracts

- **Old injectors keep running.** Store revisions are pinned to the release they were checked against, and newer loaders run them with that release's `injector.exe` ([loader-gui.md](loader-gui.md)). So `list`, `agent-version` and `load` with their JSON answers, and the whole `run` protocol (arguments, header lines, `MODULES`/`SCRIPT`, the stdin lines after the script and every stdout line the loader reads) must keep working between a newer loader and every older injector still pinned: change them only by adding. A loader treats a pinned injector without `proxy-version` as having no proxy support. When a change can't be additive, retire the older releases (`scripts.retire_injector`). Everything else the loader reads only has to match its own release.
- **Adding a global**: implement and bind it in `sandbox.rs`, add the `offline` stub, add its type and wrapper to `sdk/luau/modules/host.luau` and document it in `sdk/luau/docs/host.md`.
- The line formats shared with `src/loader` change on both sides together.

## CLI

The full command list is the match in `src/injector/src/main.rs`. Every command prints JSON `Result<T, String>` except `run` and `check`. `serve` is the JSON-lines server the loader uses as its Wine backend.
