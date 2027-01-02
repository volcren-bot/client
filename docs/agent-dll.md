# agent (`src/agent`)

`agent.dll`, a `cdylib` injected into the game client; the only component that touches client memory directly. Windows x64 only. Offsets and client internals: [reverse-engineering.md](reverse-engineering.md).

## Lifecycle

- **Load:** the DLL ships only inside `injector.exe`. `injector load` writes it to `%TEMP%\agent\agent-<version>.dll`, so a new build can replace a loaded one, and `LoadLibraryW`s it. Only `DllMain` is exported; everything else goes through shared memory, named events and window messages.
- **Start:** `DllMain` finds the `JagRenderView` window and starts `hooks::start` on its own thread, which hooks the proxy first (below), so no connection slips past it, then creates the mappings, hooks WndProc, patches `GetFocus`, hooks the swap, runs every offset rule with its detours, and starts decoding loc and varbit definitions from the client's disk cache on a thread of its own (`definitions::start`). The cache folder is found by `decode::client_cache` ([injector-and-sandbox.md](injector-and-sandbox.md)).
- **Per frame, game thread** (`client/frame.rs`, after the client's draw step): publish the models drawn this frame, advance the act job, copy the finished menu for the worker. The hider runs just before the draw step.
  - Renderer modes 1 and 3 present from a render thread, so the swap hook isn't on the game thread there. The frame rule finds the game thread's tick; its detour reads the draw step from the app object's vtable on the first tick and hooks it, so this work runs on the game thread in every mode. Until then (or if the rule doesn't match), the swap hook does it.
- **Per frame, swap hook:** store the viewport, bump `frame_serial` and signal `AGENT_FRAME_<pid>`; capture pixels only when a reader set `capture_enabled` (only `injector screenshot`; Luau never reads pixels); draw the UI layer.
  - The overlay is drawn 1:1 from the viewport's top-left at the size it was painted, so a resize never rescales it out of line with the game's pixels, and is re-uploaded only when its serial or the viewport size changes. Texels are fetched exactly (`texelFetch`), since filtering would blend the layer bit.
  - World shapes are projected in-process with the current camera, so they never lag it. Terrain is cached per scene and dropped while the game state is loading, since the scene key changes before the new heights are written. Screen shapes skip the projection and are UI layer.
  - **World layer** (`client/interface_paint.rs`): the client draws the scene, then paints every interface in one step. The agent hooks that step and draws all world drawings (world shapes and the overlay's world pixels) just before it, so interfaces cover them by their real pixels, transparency included. The swap hook draws only what belongs on top: screen shapes, the overlay's UI pixels and the cursor. If the paint rule doesn't match, the swap hook draws the world layer too, over interfaces.
  - The client caches its OpenGL state and keeps drawing after the world layer, so everything the agent draws runs inside `keeping_state`. A new draw that touches other state has to save it there. It also has to reset whatever the scene may leave behind: at some camera angles the last scene draw leaves colour writes off, which made the world layer vanish.
- **Unload:** named event `AGENT_UNLOAD_<pid>`, which works with the WndProc hook off. Start creates it first and waits on it once start ends, failed or not, so an unload sent while starting still runs. It stops the proxy watcher, hider and drawn models, unhooks (restoring `GetFocus`), drains in-flight hook calls for up to 10 s, closes the mappings and calls `FreeLibraryAndExitThread` (`client/unload.rs`).

## Input

- Unless the user ticked "Never disable input", real mouse input is dropped for `REAL_MOUSE_BLOCK_MS` after synthetic input (`SYNTHETIC` flag, which the agent strips); only our popout panels still get it (Two mice, below).
- The client drops posted keys unless `GetFocus` returns its window; swallowing `WM_KILLFOCUS` or posting `WM_SETFOCUS` doesn't help. `client/focus.rs` patches the main module's `USER32!GetFocus` import slot to return the render view, so only the client's own calls are affected.
- The window procedure still swallows `WM_KILLFOCUS`, so the client never clears its held keys on focus loss. After Alt+Tab the client has seen Alt go down but not up, and treats left clicks as Alt+clicks that pan the camera. The agent passes the client a key-up for each modifier no script is holding when focus leaves.
- The real mouse is kept from the client while a script uses it, so a button the user pressed just before would never be released there: the menu under the mouse freezes, or the camera follows the script's moves. The first synthetic mouse message releases every button the user still holds in the client (`release_user_buttons`).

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
- Options are compared with colour tags stripped, because that is how scripts read them from the menu.
- The agent only presses; the injector moves the mouse and releases the button.
- `GONE` means no model for `GONE_FRAMES`; a covered model keeps tracking until the timeout.

## Plugins (`client/plugins/`)

Our own entries in the game's popout strip. The game's XP Tracker, Loot Tools and Hiscores are hidden and replaced by ours. The game draws and lays them out itself, from patched copies of its scripts; how those scripts work is in [reverse-engineering.md](reverse-engineering.md#popout-strip).

The VOLCREN plugin (`plugins/volcren.rs`) holds all our tools as tabs. **To add a tab:** write its `draw` in `plugins/<name>.rs`, draw `assets/<name>.svg` in a 14x14 view box, run `tools/plugin_icon.py 16` on it and add it to `PAGES`.

**To add a separate entry to the strip:** draw a 28x28 `assets/<name>.svg`, run `tools/plugin_icon.py 30` on it (`Picture::Own`; `Picture::Game` takes the icon of a game entry from the client's cache instead, so we host no game art), implement `Plugin` in `plugins/<name>.rs` and add it to `BUILT_IN`, whose order is the order in the strip. Plugins from disk follow them ([plugins.md](plugins.md)); `plugins/external.rs` draws those.

- `draw` describes the whole panel each time. While a panel is open the framework calls it every `REFRESH_INTERVAL_MS` and compares the result with what is on screen, so a plugin just draws its current state and never asks for a redraw. When only texts differ, just those texts are set in place (`Code::text_changes`). Any other difference recreates every component, which makes what is under the mouse flash, so nothing that changes with time alone may change anything but a text. Keep it cheap: it runs on the game thread.
- Each control takes the closure to run when it is used, so it needs no id. A closure runs on the game thread and gets the new value; the plugin stores it, and the next `draw` shows it, on the control and on any label that reads it.
- Only the framework's own state lives outside the plugin: which dropdown is open, the slider being dragged, the page in a `Tabs`, and the box being typed in.
- A panel longer than its place scrolls by itself, with the wheel, the bar or its arrows. The scroll is ours: every position is shifted and whatever falls outside isn't created, so a long grid costs only what shows. The wheel comes from our window hook, since the script hook sees only which script ran, not which way the wheel turned. An open dropdown doesn't scroll. The fixed layout is the smallest place (`CONTENT_SIZE`).
- The controls copy the game's own settings screens (scripts 3850 and 3856 for the dropdown and its box, 1274 for tabs, the camera zoom slider in interface 116 for the slider). `gallery.rs` shows every one of them: build with `cargo fast-win --features control-gallery` and check it there after a game update or a change to a control.
- Sliders and the color picker follow the mouse from the agent's own mouse position, because redrawing the panel replaces the component the game would drag.
- **Two mice.** The client has one mouse, which a script owns while it runs, so the real mouse is kept from it then. `plugins/hand.rs` follows the real and the synthetic mouse separately, and a press the client never saw is matched to our own icons and controls (`continue_user_press`), so our panels work during a script without the client noticing. A press is either passed on or handled by us, never both.
- A drag, a held button and typing belong to the hand that started them, so a script's clicks don't end the user's.
- A press on something in the popout that is dragged or held is always ours until the button is released (`keeps_user_drag`), with or without a script and whatever "Never disable input" says. Otherwise the client would get the drag whenever a script is quiet for `REAL_MOUSE_BLOCK_MS`, and the script's next move would pull the mouse away from it.
- A box inside a panel (`Panel::boxed`) scrolls on its own. The client can't clip part of a component, so a box shows only controls that fit whole and its scroll stops at the top of a control or a grid row. It draws its content twice: once emitting nothing, to measure it, then for real. The wheel moves the box under the mouse first and the whole panel when that box is at its end.
- The VOLCREN panel's title is the logo of the website's start page (`webapp/src/routes/+page.svelte`): the flame (`flame.rs`), left out where the panel is short, and the block letters (`wordmark.rs`). Both are drawn as sprites, because the game's fonts have neither the box characters nor letters that small. Change both together.
- `Panel::tooltip` explains the control drawn just before it. The game draws it (script 6663), so it looks and moves like the game's own. The game follows the client's mouse, so while a script holds that one the panel draws a copy under the user's mouse. A control whose menu option already says it all uses `explain_apart`, which draws only the copy.
- Edit boxes, numbers and spinners are ours (`plugins/typing.rs`), because the game's own ask in the chatbox. While one is being typed in, the window hook takes the keys and the client never sees them, so typing can't reach the chat or a hotkey. The character that follows a taken key is taken too, even when that key ended the typing: otherwise Enter would also open the chat.
- The injector marks the keys it posts (`input::SYNTHETIC_KEY`, a reserved bit the hook strips), and an edit box never takes those, so a script can type while the user is in a box.
- A number is sent when the typing ends, not per key, because half a number is often outside its range. The control shows a sent number until the plugin draws it, so quick clicks on `+` add up while a plugin in another process catches up.
- The panel isn't redrawn for `CLICK_SETTLE_MS` after the mouse button goes down: the client handles a click a moment later, and a redraw in between replaces the component that was clicked.
- The color picker is ours, since the game has none. Its square is one opaque sprite per hue step, not translucent layers, because of the white fringe below. `ColorPicker` remembers the hue, which black and grey lose.
- **No packet.** Slots start at `FIRST_SLOT`, far outside the range the server enables, and every click runs a script id that only our lookup answers. Never use a slot or script id the game could own.
- **The game's three panels are ours** (`plugins/xp.rs`, `loot.rs`, `hiscores.rs`), but their data and lists stay the game's, so nothing is recorded twice and the user's lists hold with and without the agent.
  - The game's icons stay in their slots, only hidden. The script that creates them also sets the listener that keeps the XP numbers current.
  - `plugins/game.rs` asks the game: an `Ask` runs game opcodes and scripts and stores each result in a made-up client variable, which the hooks in `varc_log.rs` take before the client sees it. An answer is whole or `None`, since a script that fails stops halfway.
  - `draw` may run inside the game's script lookup, so it never asks. Plugins ask in `update` and `work`, and a click queues its change with `game::later`.
  - Reading one item of a loot source makes the game go through all its kills, up to tens of milliseconds. `loot.rs` therefore reads a little at a time in `work`, rests in proportion to what it cost, and rereads only a source whose kill count changed. The game itself lists only its 10 latest entries, so ours starts there too: every entry more costs reading, and the totals count only what is listed. It starts `SETTLE_MS` after the last loot script, because the kill is counted before its items arrive.
  - What a script gained shows above the game's trackers: XP (`plugins/run_xp.rs`) and what it earned and spent (`run_loot.rs`). The loader's run page shows both too, from its own reads and the run's `LOOT` lines. `runs.rs` takes a run from the mutex every `injector run` holds (`ipc::run_mutex_name`), so MCP runs and hand runs count without a message from the loader. Anything else that asks whether a run is active must open that mutex and never create it, or the agent sees a run that isn't there.
  - XP, goals and actions left are read after the game runs its own stat listener (script 5451) or goal script (5538), and when a run starts or ends. The timer only moves times and rates. The game adds to a tracker's time in steps of 60 cycles, so the session clock counts real time between them.
  - The run's loot comes from the injector ([injector-and-sandbox.md](injector-and-sandbox.md)) through the `run_loot` block of the plugins page. The game prices it, so both parts of the panel value an item alike.
  - A run that gained nothing leaves no result and brings back the one before it, because single MCP and plugin actions are runs too.
  - Call only game scripts that change data. Most of the game's button scripts also redraw its own panel, which isn't there.
  - Each plugin lists the game scripts it relies on with fingerprints and shows a notice instead when one differs. After checking the new scripts, update them.
  - Switches the server saves (Ground Items, the lookup option) are only shown, and a Settings tab of ours holds only our own options. In Hiscores, the button opens the server's Settings window (`plugins/settings_link.rs`): we press the game's own "All Settings" button from a script, which the server accepts at any time, and fill in the search. Opening that window ourselves would leave the server thinking it is closed.
  - The search is filled in by pressing the window's own Search box once it is open. That press also tells the server a search is on. Without it the server doesn't know the rows of the results, and the ones that open a text box do nothing.
  - "Lookup" on a player runs script 7542, which would ask the server for its panel. We answer it with a script that only takes the name.
  - A panel the server has open (varbit 13090 isn't 0), as when the agent loads over one, is closed by pressing the game's icon from a script. Ours show once the server has closed it.
- **Always shown.** "Popout panel (desktop)" in the game's settings hides the whole strip, and so does turning off every entry. The server stores the first on the account, so we never change it: our copy of the strip script asks our copy of script 5357, which ignores both. With the setting off only our entries show.
- **Lifetimes.** The game counts references to the scripts we hand out. A script is freed only when its count is back at `HELD` and no script is running; the patched originals stay referenced for good.
- **Fingerprints.** `prepare` compares the scripts it builds on with exact fingerprints and adds nothing when one differs, so a game update can remove the plugins but not run a wrong patch. After checking the new scripts, update the fingerprints and patch positions in `strip.rs`.
- Icons have hard edges because the game draws half-transparent pixels with a white fringe.
- Unload closes a panel we opened, then redraws the strip without our entries, before anything is unhooked.

### Account Settings (`plugins/account.rs`)

The settings of the logged-in account: bank PIN, lamp skill, house, transportation and worlds. The plugins process keeps them ([plugins.md](plugins.md#account-settings)), so the panel works with the loader closed; the agent only shows the page that process writes and asks for changes.

- Blocks of the plugins mapping carry it, all `decode::account` types: `account_asked` and `account_page`, both with the plugins process. The page brings its own options and labels, so the agent keeps no list of skills, furniture or transports.
- A change stays in `account_asked` until the page answers its number. Until then the panel previews it (`Page::preview`), so a click shows at once.
- Changes nobody can answer are dropped, so a typed PIN never waits in memory.
- A page is shown only for the account it names, and a half-typed PIN is dropped when the account changes.
- `Panel::digits` draws what is typed as stars. `Block::publish` clears what a longer write left behind, so an answered PIN doesn't stay in the mapping.

### Overview tab (`plugins/overview.rs`)

The agent owns everything on this tab; neither the injector nor the loader knows about it.

**Saved** (`client/saved.rs`): the cursor (`cursor.txt`), the input choice (`input_block.txt`), the Loot Tools settings (`loot_tools.txt`) and the Renderer boxes (`renderer.txt`), in `%LOCALAPPDATA%\agent` (in the Wine prefix on Linux), read before the first frame. All clients of a user share the files: the last change wins, and the others pick it up when their agent next loads. The event thread writes it half a second after the last change, never the game thread, and unload writes a pending one at once.

**Not saved:** the display name and the fake XP, because they belong to one client. Both are undone when the agent unloads.

- The display name (`client/name.rs`) replaces the local player's name in memory and is written again each time the client decodes that player's appearance. It is tied to the account it was set for, by the clean name the client keeps beside it (`account_name` in the game state, which stays real). Scripts read the replaced name as `player_name`. Text already on screen changes when the client redraws it.
- Fake XP (`client/total_xp.rs`) adds a random offset to the total XP wherever the client is about to draw it. Skill XP in memory stays real, so scripts and stats aren't affected.

### Development tab (`plugins/developer.rs`)

Its boxes only set `dev_options` in the shared header. The overlays need the injector's readers and pathfinding, so the plugin process draws them (`src/injector/src/plugins/highlights.rs`): it comes from the same build as the agent and needs no loader. A script run reads the debugging bit itself, so that box works for every run, with or without the loader. A new agent starts with all of them off.

### Renderer tab (`plugins/renderer.rs`, `client/hider.rs`)

Its boxes set a category mask; the agent applies it through the client's own render switches, so hidden things are neither drawn nor clickable. The boxes are saved, but only the user's own clicks: a box a script's model read turned off comes back with the next agent.

- Runs only from the draw step hook, since the category predicates are client functions.
- Each frame it walks only the categories that are on or still have something hidden. It runs before the client's draw, so something new is hidden before it is first drawn. It checks the flag of everything it hides each frame, because the client reuses a gone actor's address for a new one whose flag is clear. It writes only to entities found in this frame's walk and restores only flags it set itself; a tracked address the walk no longer finds is dropped without a write, since its object may be freed.
- "Spot animations" covers those on tiles and those on actors. A hidden actor's own are hidden with it.
- A model read of something hidden clears that category's bit, so the next frame shows it and its box turns off. That read itself finds no model.
- "Ground detail" is the floor decorations that can't be clicked, so useful ones stay. It and "Lower floors" stand in for a low-detail mode. The client's own low-memory flag is never set, because the login packet reports it to the server.
- "Lower floors" (`client/lower_planes.rs`) raises the scene's lowest drawn plane to the player's each frame. It keeps the game's own value to put back, and takes a value it didn't write as the game's new one. Model reads only look on the player's plane, so scripts lose nothing to it. The box is missing when its rule doesn't match.
- "Ground" (`client/ground.rs`) hands the client's two ground draws a tile without colours or texture. Skipping the draws would also lose the mouse check inside them, and with it "Walk here". Nothing in the scene is changed.
- "Hide minimap" (`client/minimap.rs`) hooks the game's own minimap draws instead of setting flags. The game paints ground, walls and object sprites into one picture per area and floor and only rotates it each frame, so a change to those boxes makes the game repaint the picture once. "Whole minimap" uses the game's own blacked-out state for the length of the draw. Hidden dots are still handed to the game, too far away to be drawn, because its dot draw frees the name it is given. The whole minimap was about 1% of the game thread at a crowded Grand Exchange, so these boxes are for a clean map more than for CPU.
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
- `client/input_watch.rs` logs what happens to input around focus changes under `Input`: focus and mouse-leave messages, another window taking the mouse capture (not the release after every click), Alt/Tab/Windows/Escape key messages that reach the render view, the client window going to the background or minimized, frames stopping, the window procedure or `GetFocus` patch being replaced, the client drawing to a window other than the hooked one, and click jobs that time out. It exists to diagnose scripts that stop clicking after the user switches windows on Windows; remove it once that is understood.

## Event logs

`packets.rs`, `script_runs.rs`, `varc_log.rs` and `item_log.rs` detour client functions and append to the shared rings ([ipc-protocol.md](ipc-protocol.md)).

- Hooks run on the game thread (packet send: network thread), copy only what they need and return fast.
- The client runs scripts many times a frame, and each memory read is a `ReadProcessMemory` call, slow under Wine. Whatever runs after every script (`strip::after_scripts`) must test its own flags before it reads the client: listing the open interfaces there on every script cut the frame rate to a third.
- `packets.rs` checks the local player's server tile before each packet receive and publishes changes, so no tick's move is missed however slow a script is.
- Scripts the client starts without an event aren't logged; varc and item writes that leave the value unchanged aren't logged.

## Gotchas

- A panic in a hook kills the client: wrap hook bodies in `catch_unwind`.
- Save and restore OpenGL state around overlay drawing (`graphics::keeping_state`).
