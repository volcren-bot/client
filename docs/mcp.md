# MCP server (`loader mcp`)

The loader binary doubles as a stdio MCP server, so any agent CLI can drive the user's game clients and write scripts. Code: `src/loader/src/mcp.rs`, `mcp/`, `workspace.rs`.

## Why it works this way

- **Headless.** `loader mcp` never waits on the loader window. It reads the window's saved settings from `app.ron`, its keyring sign-in and the SDK it unpacks into the cache, and runs scripts itself. Runs stop when the agent closes stdin. The only channel to the window is each run's record in `<data>/agent-runs/`, which the window shows, and the `.control` file beside it, through which the window can stop, pause or update the run's settings.
- **The agent acts through Luau, not clicks.** A model turn is far slower than a game tick, and per-click control would bypass the SDK's human-like input, so the only way to act is `run_luau`: a short script in the same sandbox as editor scripts. Agents get no power editor scripts lack.
- **Store scripts run, but their source never reaches the agent.** `run_store_script` takes a script id and settings, and the files go from memory to the injector's stdin as in the window. No tool returns them or writes them to disk.
- **Agents never spend credits unasked.** Anything the quote puts a price or an extra-session fee on, free scripts included, needs the user's approval first (`approval.rs`). The window is its own process, `loader approve`, because the server is headless and the loader's window may be closed or hidden, where it draws no frames. Only an explicit yes runs the script: closing the window, no answer within `ANSWER_WITHIN` or the agent exiting all start nothing. A session that comes back dearer than the approved quote is ended before the script runs.
- **Agents suggest store scripts, users pick.** The instructions ask agents to check the store before writing a script for a whole activity, and when single requests add up to one. `run_luau` and `store_scripts` repeat it in their descriptions, since some agent apps don't show the model a server's instructions.
- **No community scripts.** They aren't reviewed, and their warning lives in the loader's window.
- **Actions are built-in scripts, not new powers.** Writing a script for one click takes longer than many situations last (a random event NPC leaves within about a minute), so `talk`, `interact`, `use_item_on`, `open_bank`, `solve_puzzle`, `travel` and `travel_plan` each run a fixed `mcp/*.luau` script (`solve_puzzle`'s is the injector's `plugins/solve_puzzle.luau`, which side-loaded plugins run too) through the same path as `run_luau`, with their arguments as its settings. They hold the client's lock and are metered as runs.
- **Layouts reach the window as files.** The window owns its layouts in memory and rewrites `app.ron` every 30 s, so `save_layout` writes one `<data>/layout-saves/<nanos>-<pid>.json` (renamed into place from a `.part`) and the window takes and deletes them about once a second, replacing a layout of the same name. While its layouts are unreadable it leaves them, so a newer loader still gets them.
- **`game_state` reads memory, not a script.** It goes through the injector like the window, so it works while a run holds the client and isn't metered. Sections are opt-in and scene sections are cut by `name`, `radius` and `limit`, because a full read fills an agent's context.
- **Bank PINs never reach the agent.** Every run gets the loader's `PINS` header and accounts, so the injector enters the PIN when a script asks; the instructions tell agents to rely on that.

## Invariants

- **One script per client, across processes.** `Script::start` takes an exclusive lock on `<data>/clients/<sha256(target key)[..16]>.lock`, released when the process exits. The window and every `loader mcp` share it. Lock files are never deleted: deleting one would let two holders race.
- **Shared refresh token.** Supabase rotates refresh tokens, so `Api::refresh` uses the keyring's token when there is one (another process may have rotated it) and clears the keyring on rejection only if it still holds the rejected token.
- **Sign-in gates the client tools.** Everything but `clients`, `sdk_docs` and `check_luau` needs the loader's saved sign-in.
- **Agent sessions meter every run but store runs** (free, `/launcher/agent-sessions` in the API README). A run is refused if its session can't start, heartbeats every `heartbeat_seconds` (clamped 10 to 120) and ends it on exit; `ended: true` on a heartbeat starts a new one.
- **Run output.** Each run keeps its last 5000 lines for `run_output`; every line also goes to its record (kept a day), whose path `run_output` returns. `run_luau`'s `history: false` keeps the run out of the window's history once it ends; agents use it only when the user asks.
- **Store runs are ordinary billed sessions** (`session::prepare` and `session::keep`). The run counts as over only once its session has ended and, after a pinned injector, the current agent is loaded back. While a pinned run goes on, `load_agent` refuses and `game_state` fails with the protocol mismatch.
- **A pinned release that can't use proxies is refused** on a client with a proxy on, since the server has no dialog to accept the exposed IP.
- **"Don't ask me again" is kept per username** in `<data>/agent-credits.json`, not in `app.ron`, which the window overwrites. The settings' System tab shows it and takes it back. It guards against surprises, not against an agent with a shell, which could write the file itself.
- **Store settings start from the manifest's defaults**, never the values the user last used in the window. Values the form wouldn't keep are refused before anything is billed, and a layout setting takes a saved layout's name.
- **Settings come from the manifest.** A run of `path` takes the defaults of a `manifest.json` beside it, overridden by the tool's `settings`; a snippet gets `{}`.
- `loader mcp` holds a share of `loader.lock`, so the window never self-updates under a running server.

## SDK and analyzer

- `sdk_docs` reads the SDK from `sdk::dir` ([sdk.md](sdk.md)). `run_luau` passes `--sdk` only when the settings name an SDK folder; otherwise the injector's own SDK runs.
- `check_luau` runs `luau-analyze` from beside the loader executable (shipped in releases), else from `PATH`, and returns the diagnostics for the checked file only. Snippets are checked from the workspace, so `@volcren` resolves through its `.luaurc`.

## Workspace

`<data>/workspace` holds `.mcp.json` (registers this loader's `mcp` command), `.luaurc`, `AGENTS.md` and `CLAUDE.md`, rewritten by `workspace::prepare` when they differ, each time the Terminal page opens and before each run or check. The Terminal page starts its shell there, so an agent CLI launched from it finds the server with no setup. `runs/<pid>.luau` keeps the last snippet run on each client and anchors its relative `require`.
