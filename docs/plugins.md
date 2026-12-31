# Side-loaded plugins

A plugin is a folder of Luau that adds its own entry to the client's popout strip. The strip, the panel and the controls are the agent's ([agent-dll.md](agent-dll.md)); this page is about the plugins that come from disk.

## A plugin's folder

`%LOCALAPPDATA%\agent\plugins\<id>\`, inside the Wine prefix on Linux. It is ours and not the game's own folder, which may need admin rights and which a game update may replace.

- `manifest.json`: `name` (24 characters at most), `version`, optional `order` (the lowest comes first in the strip; plugins without one follow, by folder name) and optional `settings`, in the format of a script's manifest but with only `label`, `check`, `choice`, and `number` with a whole `min` and `max`. An optional `consent` (400 characters at most) is a yes/no question, see below. Unknown keys are refused.
- `main.luau`: returns `Plugin.new(...)` from `@volcren/plugin`. It may `require` its own `.luau` files by relative path.
- `icon.png`: shown at 30x30. A larger image keeps its middle and a smaller one is centered. A pixel is either opaque or gone, because the game's sprites have no partial transparency.

A folder that can't be loaded is named in the Overview tab and the agent log, and the others still load. `print` and errors go to the agent log under the plugin's name.

A plugin with settings gets a second tab that shows them. That tab, reading and saving them is all in `sdk/luau/modules/plugin.luau`; the process only passes the fields in.

## Saved data

`%LOCALAPPDATA%\agent\plugin-data\<id>\<name>.json`, apart from the plugin's folder so that installing it again keeps the data. The settings are the file `settings`. All clients of a user share the files and the last one to save wins, so data about an account belongs in a file named after it. `src/injector/src/plugins/data.rs` limits the names, the size and the number of files, because a plugin chooses all three.

## Consent

A plugin with a `consent` text shows it in a yes/no window, and none of its code runs until the user says yes. The process asks, not the plugin, so a plugin can't skip it (`src/injector/src/plugins/consent.rs`). A yes is kept in `plugin-data\<id>.consent`, outside the folder the plugin can write to, with the text it was given for: another text asks again. A no isn't kept.

## Plugins in this repo

`plugins/<id>/` holds the ones we ship, one folder each. To add one, add its folder: `src/injector/build.rs` builds every folder there into the injector and the loader lists it, with nothing else to register. Files starting with a dot and `.svg` files stay out. `sdk/luau/tools/lint.sh` checks the plugins with the SDK, and a test in `src/injector/src/plugins/bundled.rs` installs and loads each.

**Raise `version` in the manifest with every change to a plugin.** The loader offers an update only when the installed version differs, so a user's own edits aren't reported as outdated.

The loader's client page installs, updates and uninstalls them through `injector bundled-plugins`, `install-plugins <id>...` and `uninstall-plugins <id>...`. Installing replaces the whole folder, and uninstalling keeps the saved data. Both then ask every client with this agent to reload its plugins, since clients share the folder. Only a bundled id is accepted, so neither can touch a plugin the user added.

**Banked Experience** is a port of [TheStonedTurtle/banked-experience](https://github.com/TheStonedTurtle/banked-experience) under its BSD 2-Clause license, which must stay beside it. `data/training.luau` is generated: `python3 tools/banked_experience.py <folder with Activity, ExperienceItem and Secondaries .java> <RuneLite's gameval ItemID.java> plugins/banked_experience/data/training.luau`. `data/modifiers.luau` is written by hand from its `Modifiers.java`. It differs from the original on purpose: an item's output counts only towards the same skill, the bank is remembered per account between sessions, and the panel follows changes at once. The fossil chest and the potion storage aren't read yet.

**Puzzle Solver** is a port of [RuneLite's puzzle solver](https://github.com/runelite/runelite/tree/master/runelite-client/src/main/java/net/runelite/client/plugins/puzzlesolver) under its BSD 2-Clause license, which must stay beside it. The solving is the SDK's (`puzzle_box.luau`, `light_box.luau`). An arrow points where the gap goes, as in the original, so the arrows make one line to click along. A light box doesn't tell what its buttons do, so the plugin learns it from the lights that change after a press, and only when a single button was under the mouse in the time an answer takes. The Monkey Madness puzzle and the Varrock Museum quiz of the original aren't ported.

**Skill Calculator** is a port of [RuneLite's skill calculator](https://github.com/runelite/runelite/tree/master/runelite-client/src/main/java/net/runelite/client/plugins/skillcalculator) under its BSD 2-Clause license, which must stay beside it. `data/actions.luau` is generated: `python3 tools/skill_calculator.py <RuneLite's skillcalculator folder> <RuneLite's gameval folder> plugins/skill_calculator/data/actions.luau`, then formatted with `stylua`. `data/bonuses.luau` is written by hand from its `skills/*Bonus.java` and the exclusions in `skills/*Action.java`. It differs from the original on purpose: free worlds show everything, because plugins can't tell an item is for members.

**Tears of Guthix** is a port of [jcarbelbide/tog-crowdsourcing](https://github.com/jcarbelbide/tog-crowdsourcing) under its BSD 2-Clause license, which must stay beside it. It reads and adds to the same list, `https://www.togcrowdsourcing.com/worldinfo`, so its requests must stay in the original's format and must never send an order that wasn't watched in full: the site takes one per address and world, and it can't be corrected. The six streams appear one game tick apart and then pause, which is how `streams.luau` finds the first one. Like the original it always shares and has no setting for it: the consent text says so, and whoever says no doesn't use the plugin.

## Where it runs

`injector plugins <pid>` is one process per client that reads the folder and runs every plugin (`src/injector/src/plugins/`). It is not in the agent, so a plugin that crashes, hangs or fills its memory can't touch the game.

- `injector load` starts it when none is alive, so it comes with the agent whoever loads it. It outlives the loader and exits when the agent unloads, the client closes or another one claims the client.
- It runs from a copy in the temp folder, because a running `injector.exe` can't be replaced by an update on Windows.
- Before starting it, `load` stops its own standard handles from being inherited. The loader reads `injector load` until its output closes, which a child holding it would never let happen.
- `load` can return on the status a previous agent left behind, so starting the process waits for `agent_loaded` in the plugin mapping first.

Each plugin has its own thread and Luau state. A call that takes over 5 s, any error, or more than 128 MB stops that plugin until the next reload, and its panel says why.

## What a plugin may use

Plugins read the game and draw their panel. `PLUGIN_GLOBALS` in `sandbox.rs` is the list of globals they get; every other one is replaced by a function that raises, so a new global is closed to plugins until it is added there. **Never add one that sends input, reads the account's PIN or settings, or reaches the network.** A few narrow actions are the exceptions, and all are the process's to refuse:

- `plugin_request` (`Plugin.request`) asks the loader for a web request. It needs a `consent` text, and the loader performs it only for a host on its HTTP whitelist, where `PLUGIN_HOSTS` holds the ones our plugins need. The loader's own `User-Agent` is replaced, so a site can't tell the request comes from VOLCREN. Without the loader open, the request fails.
- `plugin_hop` and `plugin_solve_puzzle` (`Plugin.hop`, `Plugin.solve_puzzle`) run one of the fixed scripts in `src/injector/src/plugins/action.rs`, in a run of its own. They work only while a control calls back, so nothing acts without a click, one at a time per client, and are refused while a script runs, which `run` shows by holding the mutex `AGENT_SCRIPT_RUN_<pid>`. A plugin can stop the action but can't pass it a script: **a new action is a new fixed script there**, never an argument with code.

Files outside the plugin's folder can't be required.

## Drawing over the game

A plugin's `paint` fills a `Canvas`, on its tiles or at screen pixels, ten times a second whether its panel is open or not. The agent draws the shapes ([ipc-protocol.md](ipc-protocol.md), the `PLUGINS` channel), so what is on a tile stays there while the camera moves between two paints and hides under interfaces. Screen shapes are drawn over interfaces and must be placed anew on each paint, from the component they mark. A plugin that stops is wiped at once. All plugins share one channel, so a drawing that no longer fits is left out, logged once and tried again on the next paint.

To mark a component we draw over it and don't change it: the client rebuilds its interfaces at will, which would drop our components and texts.

## The mapping (`ipc::plugins`)

`AGENT_PLUGINS_<pid>_<protocol>`, created by the agent, with the wake event `AGENT_PLUGINS_WAKE_...` that the agent sets whenever it wrote something.

- The agent writes which plugin is open, how many reloads were asked for, and the ring of presses. The process writes the listing and the open plugin's drawing, both `decode::plugins` types as postcard.
- Every reload has a new `generation`, and a drawing or a press for another one is ignored.
- The `account_` blocks aren't for plugins: they belong to the Account Settings panel ([agent-dll.md](agent-dll.md)).
- One web request at a time is in the mapping, and the loader polls for it (`src/loader/src/plugin_web.rs`) and writes the answer back. Both are JSON and carry the request's id.
- A press carries a number and, from an edit box, its text.
- A press names the drawing it was made on, and the runner keeps the last few drawings' callbacks, so a click on a panel that has just changed still runs what the user saw.
- The agent takes the plugins out of the strip when the process dies.

## Account settings

The process also serves the agent's Account Settings panel (`plugins/account.rs`), because it lives as long as the client and the loader may be closed. `accounts.rs` is the store it shares with the loader.

- One file per account, `<hash>.json` in `accounts/` of the data folder the loader names in `VOLCREN_DATA`. Script runs read it too (`account::saved`), so a change reaches a running script without the loader. Only this process changes one, and an account is logged in on one client at a time, so nothing is overwritten. An agent loaded without the loader has no folder, and its panel says so.
- Everything but the PIN is readable, since none of it is secret. The PIN is sealed to the public key in `pin.key` (`SealedPin`), together with the account's hash so that it opens for no other account. **The secret is only ever in the loader and the keyring: never give it to this process or the agent**, which can replace a PIN but not read one back.
- Each change carries a number, and the page answers with the last one applied, so a change is applied once however often it is read. Every value is checked against what the panel offers (`edit_for`).
- `travel.rs` keeps the travel data scripts use: it checks for new data once a day and does Update and Roll back, all without the loader. The clients share one folder, so a file lock lets only one change it at a time.
- Reading the house replaces the saved pieces only when the logged-in account is still the one that asked and is inside a house. It can't tell whose house it is.
- `worlds.rs` decides which worlds start on: game modes, dangerous worlds and total level worlds start off. A file keeps only the worlds changed from that, so a new world, or one whose type changes, follows the rule. `Host.world_choices` applies the same rule for scripts, so the panel and the hoppers never disagree. The SDK's own `is_safe` only serves scripts that ask for `"safe"` worlds.
- Worlds the account can't use are greyed out and forced off by `Page::bar_worlds`, live and only in the shown page: the saved choice stays and returns with membership or the level. Membership is varp 1780, the days left. On its last day that may read 0, so being on a members world counts too.
- The client's world list has one region for the whole US. The game's own switcher splits it by enum 4992 (`LONGITUDES`), and so do we.
