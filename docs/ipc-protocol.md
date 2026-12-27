# ipc (`src/ipc`)

Shared-memory contract between the agent (writer, in the client) and the injector (reader; the loader reaches it through the injector). `no_std` + `alloc`, no dependencies.

## Protocol version

- Any change to a layout, a message id, a `worker_kind` or a field's meaning bumps `PROTOCOL_VERSION`, and updates in the same change the agent writer, the readers in `src/decode` and `src/injector/src/win.rs`, the layout tests and `sdk/luau/modules/host.luau` if Luau-visible types change.
- `Header` and the state block both carry the version; readers reject a mismatch as `Incompatible`, which means a stale agent or injector (reload the agent).

## Concurrency invariants

- State (`AGENT_STATE_<pid>`) is sequence-locked. One writer per field group; readers detect torn reads and retry. Always read through the `Shared` accessors, never raw.
- Readers reach every mapping but the proxy page through `ipc::Mapped<'a, T>`, whose methods are safe. The one unsafe step is `Mapped::attach`: the view must cover `size_of::<T>()` and stay mapped for `'a`, and writing methods need a writable view.
- Logs (packets, scripts, items, varcs, the agent's own lines) share `ring.rs`: a writer on any thread claims a sequence with `fetch_add`, blanks the slot's `commit`, fills it, then stores `sequence + 1` in `commit`. A reader's copy counts only if `commit` matched before and after it, otherwise it counts as dropped.
- Each log exists only when its offset rule matched; readers must handle its absence.
- The agent log (`AGENT_LOG_<pid>`) has no offset rule and isn't closed on unload, so its sequence keeps rising across reloads and a reader's `since` stays valid.
- Log subscribers create an auto-reset wake event, claim a bit in `subscribers` and block. The agent signals matching subscribers per entry and clears bits whose event it can no longer open. Packet subscribers set a per-opcode `Filter`; script-run subscribers set up to 16 script ids.
- `InterfaceLayout::ui_scale` 0 means the client has no UI scale (builds before 2026-09); readers use 1.
- `Movement` is seqlocked with one writer (the receive hook). `layouts` are written once at hook time, then `layouts_ready` is set; read nothing before it.
- A packet layout slot may carry a `packets::Name` and an `order`: entry `i` is the field index of the name's role `i`. The agent publishes a name only when its role count matches.
- Overlay is double-buffered: the injector paints the slot the agent isn't showing, then bumps `overlay_serial`. Each slot's row stride is the viewport size it was painted at (`overlay_sizes[slot]`, stored before the bump); the viewport can change between paints, so readers use that size, never the current one.
- Overlay owner: each paint writes the painter's pid to `overlay_writer`, and the agent shows the overlay only while that process lives, so a killed run leaves nothing on screen. A painter keeps the shown pixels only when it is the current writer. The one-shot `injector overlay` command therefore draws nothing that lasts; draw through `serve` or a run.
- Overlay layers: every non-transparent overlay pixel carries its layer in alpha's lowest bit (`ipc::tag_alpha`): 1 UI, 0 world. Every painter must tag every pixel, or its pixels land on a random layer.
- `dev_options` in the header has one writer, the agent. A bit below 24 is an entry of `dev_options::OVERLAYS`, whose order is therefore part of the protocol.
- `frame_serial` is unaligned in the packed `Header`. Waiters on `AGENT_FRAME_<pid>` re-read it in slices because another waiter may consume the auto-reset wake.

## World shapes (`world_shapes.rs`)

- World drawings are retained `decode::shapes::Shape`s (postcard), not pixels: the agent projects them every frame with that frame's camera, so they follow the camera with no repaint and no writer awake. Points are world units (128 per tile), so a scene reload doesn't move them; `ScreenLabel` alone is anchored at a screen pixel.
- New `Shape` variants go at the end of the enum to keep older variants' encoding; an agent that can't decode a list draws nothing on that channel.
- `AGENT_WORLD_<pid>_<protocol>` is its own mapping, so a hot reload never has to grow `AGENT_DATA_<pid>`, and the protocol in the name keeps another protocol's agent off it.
- Four seqlocked channels, one writer each at a time: `VIEW` (the Development tab's overlays, from the plugin process), `INSPECTOR` (the outline of the widget selected in the loader), `SCRIPT` (the running script's `debug_shapes`) and `PLUGINS` (what all of a client's side-loaded plugins paint, joined by their process). Being apart, none of them can erase another's drawing. Each publish replaces the channel and records the writer's pid; the agent drops a channel once that process exits, so its writer must stay alive while its shapes should show.
- Label fonts are published once into the font block by the first writer that sends a label, since only the injector reads the disk cache. Labels draw nothing until then.
- A `Loc` shape draws the model the client drew for that loc this frame, so it animates with it and shows nothing while the loc isn't drawn.

## Plugins (`plugins.rs`)

The agent and the plugin process share a mapping of their own; see [plugins.md](plugins.md).

## Proxy setting (`proxy.rs`)

- `AGENT_PROXY_<pid>` is one 4096-byte page in every version, so any release's agent maps what another created. It has its own `proxy::VERSION`, because the loader writes it for agents of older pinned releases too and asks a pinned injector's `proxy-version` first. Bump it for any change.
- The loader is the one writer (seqlocked); version and sequence 0 means off. The agent answers in `Status` with atomics, and `adopted` equal to the written sequence means that setting's sweep is done.
- The mapping lives while anyone holds it: the agent, the loader (Windows) or its `serve` helper (Wine), and `injector load` across a reload, so the new agent reads the setting before its first connection. The loader writes it again before each load.

## Requests

- Worker path: the injector holds mutex `AGENT_WORKER_<pid>` from writing `worker_request` to reading `worker_reply`, sets `AGENT_WORK_<pid>`, and the agent's listener thread serves it in-process without waiting for a frame (~17 ms at 60 fps). A stale wake shows the wrong `sequence`; the injector waits again.
- Fallback: the injector reads memory itself if the worker doesn't answer in 50 ms, replies `TOO_BIG` or an event is missing (`VOLCREN_NO_WORKER=1` forces it). Every worker read must therefore also work through `reader(..)`, except the three below, which wait 1 s instead: a slow machine needs over 50 ms to list a dense scene's locs, and a menu or model read can queue behind that.
- Window-message requests (`input::*_MESSAGE`, cache requests) run on the game thread. The agent answers only a slot's newest request, so injectors hold `AGENT_REQUEST_<pid>_<message>` around each ask, or a second asker leaves the first waiting out its 3 s timeout.
- Menu (`worker_kind::MENU`): the client rebuilds the menu in stages each frame, so a read from another thread catches a half-built list (3.3% of reads while hovering an item). The agent copies the finished menu at the end of every frame on the game thread and the worker answers from that copy, including rows, geometry and submenus, which need the client's layout routine. A copy over a second old is refused. No fallback: a raw read is what tears. A closed menu comes sorted twice, with the client's plain and Shift swap rules (`entries`, `entries_alt`), each line carrying its swap key, and both rule sets come along (`swaps`, `swaps_alt`) so the injector can place promoted lines.
- Locs (`worker_kind::LOCS`): the worker names each loc from the definitions the agent decoded from the disk cache at start, because the client's own lookup mutates its definition cache and may only run on the game thread. Until the decode finishes reads answer `DefinitionsLoading`; a failed decode answers `DefinitionsFailed` and is retried by the first read 30 s later. No fallback.
- Models (`worker_kind::MODEL`): the worker projects the model the client drew last frame ([agent-dll.md](agent-dll.md)); one it didn't draw is `None`, and a frame over a second old is refused. No fallback.
- Act: `ACT_MESSAGE` delivers `act_request`; the agent rewrites `act_state` every frame until the job ends, and the injector polls it while it drives the mouse.

## Adding a worker read

1. Write it as a plain function over a `Memory` and the `Layout` in `src/decode`.
2. Add a `worker_kind::*` id, its `decode::worker` function, its `part` flags in `decode::worker::parts` and an arm in `decode::worker::serve`.
3. In `src/injector/src/win.rs`, call `ask_worker(pid, kind, args)` and fall back to the same function through `reader(..)`.
4. Bump `PROTOCOL_VERSION`.
