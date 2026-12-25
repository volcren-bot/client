# VOLCREN Client: start here

Automates the native game client (C++ x64 PE) on Windows, or on Linux with the client under Wine. Read this, then the doc for the part you change.

## Map

| Component        | Doc                                              |
| ---------------- | ------------------------------------------------ |
| `src/agent`      | [agent-dll.md](agent-dll.md)                     |
| `src/ipc`        | [ipc-protocol.md](ipc-protocol.md)               |
| `src/decode`     | [ipc-protocol.md](ipc-protocol.md)               |
| `src/injector`   | [injector-and-sandbox.md](injector-and-sandbox.md) |
| `src/loader`     | [loader-gui.md](loader-gui.md)                   |
| `loader mcp` (agents) | [mcp.md](mcp.md)                         |
| Offsets, client internals, `standalone/`, `archive/`, `tools/memscan` | [reverse-engineering.md](reverse-engineering.md) |
| Release workflow, signed manifest, MSI | [releases.md](releases.md)          |
| `sdk/luau` (the Luau SDK scripts use) | [sdk.md](sdk.md)                   |

## Flow

- `agent.dll` runs inside the client: finds offsets at startup, hooks the OpenGL swap, the game thread's frame and WndProc, publishes state each frame to named shared memory (`AGENT_DATA_<pid>`, `AGENT_STATE_<pid>`, ...).
- `src/decode` decodes client memory for both the agent (in-process) and the injector (`ReadProcessMemory`).
- The injector opens the mappings from any process (including a Windows process in the same Wine prefix) and exposes them as a Rust API and Luau globals. Input goes back as window messages flagged `ipc::input::SYNTHETIC`.
- The loader runs each script as its own `injector run` process and reaches the backend only through the API (`/launcher/*`); see [loader-gui.md](loader-gui.md).

## Invariants

- **No hardcoded addresses.** Offset rules match code shape at runtime; a rule that doesn't match exactly one candidate fails rather than guesses.
- **`src/ipc` owns the wire format.** Any change bumps `ipc::PROTOCOL_VERSION`, with agent, injector and `sdk/luau/modules/host.luau` updated together.
- **Agent version = hash of the DLL** (`ipc::build_id`); the DLL hot reloads without restarting the client. The DLL is embedded in `injector.exe`, so an injector always loads the agent it was built with.
- **Windows code is cross-compiled** for `x86_64-pc-windows-gnu`; only the loader and the injector's non-Windows stubs are native. The released Windows loader is built on Windows ([releases.md](releases.md)).
- **Scripts see only the globals** in `src/injector/src/sandbox.rs`; `sdk/luau/modules/host.luau` is their typed wrapper, and the rest of the SDK builds on it.
- **`standalone/` is decompiled client code**: read only, keep private.
- **The agent runs in a real client**: avoid anything that could crash it.

## Build

- Aliases in `.cargo/config.toml`: `cargo fast-win` (injector with its embedded agent, `fast` profile), `cargo fast-loader`, `cargo b-injector`/`b-loader` (release, separate target dirs so they build in parallel), `cargo lint` (clippy, Windows target).
- `ast-grep scan` bans comments, doc comments included, in Rust (`sgconfig.yml`, rules in `tools/ast-grep/`). `src/injector/src/wind_mouse.rs` is exempt because it keeps the upstream license notice.
- Outputs: `target/x86_64-pc-windows-gnu/<profile>/injector.exe`, `target/<profile>/loader`. The agent alone lands in `target/embedded-agent/x86_64-pc-windows-gnu/<profile>/agent.dll`.
- The agent's tests only build for the Windows target.

## Where to change what

| Task                              | Path                                                                                                                                                                                                                                                                       |
| --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| New game state                    | offset rule in `src/agent/src/client/offsets/` → reader in `src/agent/src/client/` → layout in `src/ipc/src/state.rs` (bump protocol) → decoder in `src/decode/src/` (plus a worker kind if scripts poll it, see [ipc-protocol.md](ipc-protocol.md)) → global in `sandbox.rs` → type and wrapper in `sdk/luau/modules/host.luau`, and its page in `sdk/luau/docs/` |
| New popout plugin                 | `src/agent/src/client/plugins/`, see [agent-dll.md](agent-dll.md)                                                                                                                                                                                                               |
| What a side-loaded plugin can do  | `src/injector/src/plugins/` and `sdk/luau/modules/plugin.luau`, see [plugins.md](plugins.md)                                                                                                                                                                                    |
| Offsets broke after a game update | [reverse-engineering.md](reverse-engineering.md)                                                                                                                                                                                                                           |
| New sandbox global                | checklist in [injector-and-sandbox.md](injector-and-sandbox.md)                                                                                                                                                                                                            |
