# agent (`src/agent`)

`agent.dll`, a `cdylib` injected into the game client; the only component that touches client memory directly. Windows x64 only. Offsets and client internals: [reverse-engineering.md](reverse-engineering.md).

## Lifecycle

- **Load:** the DLL ships only inside `injector.exe`. `injector load` writes it to `%TEMP%\agent\agent-<version>.dll`, so a new build can replace a loaded one, and `LoadLibraryW`s it. Only `DllMain` is exported; everything else goes through shared memory, named events and window messages.
- **Start:** `DllMain` finds the `JagRenderView` window and starts `hooks::start` on its own thread, which hooks the proxy first (below), so no connection slips past it, then creates the mappings, hooks WndProc, patches `GetFocus`, hooks the swap, runs every offset rule with its detours, and starts decoding loc and varbit definitions from the client's disk cache on a thread of its own (`definitions::start`). The cache folder is found through the client's open handle to `main_file_cache.dat2`.
- **Per frame, game thread** (`client/frame.rs`, after the client's draw step): publish the models drawn this frame, advance the act job, copy the finished menu for the worker, apply the hider.
  - Renderer modes 1 and 3 present from a render thread, so the swap hook isn't on the game thread there. The frame rule finds the game thread's tick; its detour reads the draw step from the app object's vtable on the first tick and hooks it, so this work runs on the game thread in every mode. Until then (or if the rule doesn't match), the swap hook does it.
- **Per frame, swap hook:** store the viewport, bump `frame_serial` and signal `AGENT_FRAME_<pid>`; capture pixels only when a reader set `capture_enabled` (only `injector screenshot`; Luau never reads pixels); draw the world shapes, then the overlay.
  - The overlay is drawn 1:1 from the viewport's top-left at the size it was painted, so a resize never rescales it out of line with the game's pixels, and is re-uploaded only when its serial or the viewport size changes. Texels are fetched exactly (`texelFetch`), since filtering would blend the layer bit.
  - World shapes are projected in-process with the current camera, so they never lag it. Terrain is cached per scene and dropped while the game state is loading, since the scene key changes before the new heights are written. Screen labels skip the projection and the mask, so they show over interfaces.
  - The shader discards world-layer pixels inside the interface mask, so world drawings hide under interfaces without a repaint.
- **Interface mask** (`client/interface_mask.rs`): while the overlay or world shapes are on, a thread reads the whole widget tree in-process every 100 ms (about 7,400 widgets in resizable mode, too many for the injector at that rate) and keeps up to `MASK_RECTS` rectangles of what the client paints opaquely: visible sprites and filled rectangles. Mount widgets can't be used: resizable mode mounts large transparent containers, while the side panel's and minimap's backgrounds belong to the root. Rects covering 90% of the viewport or inside another are dropped; overlapping ones aren't merged into a bounding box, which would mask world between panels; past the limit the pair whose union adds the least area merges.
- **Unload:** named event `AGENT_UNLOAD_<pid>`, which works with the WndProc hook off. Start creates it first and waits on it once start ends, failed or not, so an unload sent while starting still runs. It stops the proxy watcher, hider and drawn models, unhooks (restoring `GetFocus`), drains in-flight hook calls for up to 10 s, closes the mappings and calls `FreeLibraryAndExitThread` (`client/unload.rs`).

## Input

- Real mouse input is dropped for `REAL_MOUSE_BLOCK_MS` after synthetic input (`SYNTHETIC` flag, which the agent strips).
- The client drops posted keys unless `GetFocus` returns its window; swallowing `WM_KILLFOCUS` or posting `WM_SETFOCUS` doesn't help. `client/focus.rs` patches the main module's `USER32!GetFocus` import slot to return the render view, so only the client's own calls are affected.
- The window procedure still swallows `WM_KILLFOCUS`, so the client never clears its held keys on focus loss. After Alt+Tab the client has seen Alt go down but not up, and treats left clicks as Alt+clicks that pan the camera. The agent passes the client a key-up for each modifier no script is holding when focus leaves.

## Drawn models (`client/drawn.rs`)

The client already poses and places every model it draws, so the agent keeps what it drew instead of building models, which would call client code only the game thread may run. Client details: Render loop in [reverse-engineering.md](reverse-engineering.md).

- The per-renderable draw stashes the renderable, orientation and placement; the pass classifier, called only for models that survived culling, records that placement with the posed model.
- Posed models are copied when recorded, because the client poses every animated model into one reused scratch model. Cached models are kept by taking one more `shared_ptr` use, so the worker can read their vertices off the game thread.
- Every use the agent adds is released on the game thread: after the draw step the new frame is published, the previous one retired, and a retired frame released once no worker read holds it. If no frame comes within a second of unload, the uses are leaked rather than released off the game thread.
- The camera is read when the frame is published, so a projection never mixes two frames.
- Boats and everything on them are drawn through the placed draw, which passes a matrix from the boat's map to view space. The agent hooks it too, keeps the matrix with the drawn model, and projects those models through it; without it there are no models aboard.
- Identical static locs share one cached model, so a loc lookup matches the renderable and the draw's tag (which encodes the tile) together; otherwise every copy would get the first copy's model.

## Act (`client/act.rs`)

Clicking a moving thing from outside the client is always a frame or more late, so the agent makes the click decision itself on the frame the client drew.

- `ACT_MESSAGE` arms or cancels one job; a new arm replaces the old one.
- Each frame: project the job's model, keep a spot on one triangle (re-picked only when it shrinks or leaves the visible area), read the menu the frame built, write `act_state`.
- It presses only when an entry matches the target and the mouse is within `near_px` of the spot plus its speed times `FOLLOW_LAG_MS`: left when the left-click entry is wanted, else right if allowed. The press is posted as a move to the position this frame's menu was built for, then the button down, so moves still queued from the injector can't shift it.
- The agent only presses; the injector moves the mouse and releases the button.
- `GONE` means no model for `GONE_FRAMES`; a covered model keeps tracking until the timeout.

## Entity hider (`client/hider.rs`)

The loader's Hide boxes set a category mask; the agent applies it through the client's own render switches, so hidden things are neither drawn nor clickable.

- Runs only from the draw step hook, since the category predicates are client functions.
- Each frame it walks only the categories that are on or still have something hidden. It writes only to entities found in this frame's walk and restores only flags it set itself; a tracked address the walk no longer finds is dropped without a write, since its object may be freed.
- A model read of something hidden clears that category's bit, so the next frame shows it and the loader's box turns off. That read itself finds no model.
- Unload asks the next frame to show everything again; if none comes within a second, the flags stay.
- Identical static locs share one renderable, so hiding a loc kind hides every copy of a loc that also sits in another slot kind.

## Proxy (`client/proxy.rs`)

The loader's per-client SOCKS5 proxy. The client opens every connection, HTTP included, with a plain `ws2_32!connect` and pings worlds with the `Icmp*SendEcho*` family, so the agent detours those exports, which catches every caller in the process.

- **Connect:** loopback goes straight through. With the proxy on, a TCP connect runs the SOCKS5 handshake synchronously in the caller's thread, then returns 0, which a non-blocking caller also accepts. The 8 s deadline stays under unload's 10 s drain. A failure never falls back to a direct connection.
- **Fails closed:** a UDP connect, or a setting it can't read, blocks outside connections. If `connect` can't be hooked the status says `UNHOOKED` and the loader shows a problem. With the proxy on, pings time out: ICMP can't go through SOCKS5 and would show the real address.
- **Sweep:** on each new setting the watcher shuts down every connected socket whose peer is neither loopback nor the proxy, so the client reconnects through it; that covers connections from before injection and from a reload gap. Sockets come from the process's handle table plus direct connects still in progress. It uses `shutdown`, never `closesocket`, because the client owns the handle and a reused handle would close someone else's socket.
- **Switching proxies:** the hook remembers which proxy each routed socket used, and the sweep shuts those down when it is no longer the setting's; a peer test alone can't, because the old proxy may be on loopback. Rewriting the same proxy keeps its connections, since the loader rewrites it on every load. A reload forgets the routed sockets.
- **Dropped count:** the client never closes handles of ended connections; a zero-byte `send` failing with `WSAESHUTDOWN` marks one already shut down, so it isn't counted again.
- **Races:** a connect re-reads the sequence after the real call or handshake and refuses if the setting changed meanwhile.

## Agent log (`client/agent_log.rs`)

The agent writes its own lines to the `AGENT_LOG_<pid>` ring instead of a console; the loader shows them as a client's Agent output tab and attaches them to bug reports.

- The mapping is opened on the first line and its handle is never closed, so it outlives an unload and a reloaded agent appends to the same ring. Lines from before a reload are what explain why a user reloaded.
- Lines carry the SDK log prefix `[hh:mm:ss:mmm][tag]:` in the client's local time. A panic is logged under `Panic`, at most once a second per kind.
- `client/input_watch.rs` logs what happens to input around focus changes under `Input`: focus, capture and mouse-leave messages, Alt/Tab/Windows/Escape key messages that reach the render view, the client window going to the background or minimized, frames stopping, the window procedure or `GetFocus` patch being replaced, the client drawing to a window other than the hooked one, and click jobs that time out. It exists to diagnose scripts that stop clicking after the user switches windows on Windows; remove it once that is understood.

## Event logs

`packets.rs`, `script_runs.rs`, `varc_log.rs` and `item_log.rs` detour client functions and append to the shared rings ([ipc-protocol.md](ipc-protocol.md)).

- Hooks run on the game thread (packet send: network thread), copy only what they need and return fast.
- `packets.rs` checks the local player's server tile before each packet receive and publishes changes, so no tick's move is missed however slow a script is.
- Scripts the client starts without an event aren't logged; varc and item writes that leave the value unchanged aren't logged.

## Gotchas

- A panic in a hook kills the client: wrap hook bodies in `catch_unwind`.
- Save and restore OpenGL state around overlay drawing (`graphics::restore_state`).
