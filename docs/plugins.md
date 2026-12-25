# Side-loaded plugins

A plugin is a folder of Luau that adds its own entry to the client's popout strip. The strip, the panel and the controls are the agent's ([agent-dll.md](agent-dll.md)); this page is about the plugins that come from disk.

## A plugin's folder

`%LOCALAPPDATA%\agent\plugins\<id>\`, inside the Wine prefix on Linux. It is ours and not the game's own folder, which may need admin rights and which a game update may replace.

- `manifest.json`: `name` (24 characters at most), `version` and optional `settings`, in the format of a script's manifest but with only `label`, `check`, `choice`, and `number` with a whole `min` and `max`. Unknown keys are refused.
- `main.luau`: returns `Plugin.new(...)` from `@volcren/plugin`. It may `require` its own `.luau` files by relative path.
- `icon.png`: shown at 30x30. A larger image keeps its middle and a smaller one is centered. A pixel is either opaque or gone, because the game's sprites have no partial transparency.

A folder that can't be loaded is named in the Overview tab and the agent log, and the others still load. `print` and errors go to the agent log under the plugin's name.

A plugin with settings gets a second tab that shows them. That tab, reading and saving them is all in `sdk/luau/modules/plugin.luau`; the process only passes the fields in.

## Saved data

`%LOCALAPPDATA%\agent\plugin-data\<id>\<name>.json`, apart from the plugin's folder so that installing it again keeps the data. The settings are the file `settings`. All clients of a user share the files and the last one to save wins, so data about an account belongs in a file named after it. `src/injector/src/plugins/data.rs` limits the names, the size and the number of files, because a plugin chooses all three.

## Plugins in this repo

`plugins/<id>/` holds the ones we ship, one folder each. To add one, add its folder: `src/injector/build.rs` builds every folder there into the injector and the loader lists it, with nothing else to register. Files starting with a dot and `.svg` files stay out. `sdk/luau/tools/lint.sh` checks the plugins with the SDK, and a test in `src/injector/src/plugins/bundled.rs` installs and loads each.

**Raise `version` in the manifest with every change to a plugin.** The loader offers an update only when the installed version differs, so a user's own edits aren't reported as outdated.

The loader's client page installs, updates and uninstalls them through `injector bundled-plugins`, `install-plugin <id>` and `uninstall-plugin <id>`. Installing replaces the whole folder, and uninstalling keeps the saved data. Both then ask every client with this agent to reload its plugins, since clients share the folder. Only a bundled id is accepted, so neither can touch a plugin the user added.

**Banked Experience** is a port of [TheStonedTurtle/banked-experience](https://github.com/TheStonedTurtle/banked-experience) under its BSD 2-Clause license, which must stay beside it. `data/training.luau` is generated: `python3 tools/banked_experience.py <folder with Activity, ExperienceItem and Secondaries .java> <RuneLite's gameval ItemID.java> plugins/banked_experience/data/training.luau`. `data/modifiers.luau` is written by hand from its `Modifiers.java`. It differs from the original on purpose: an item's output counts only towards the same skill, the bank is remembered per account between sessions, and the panel follows changes at once. The fossil chest and the potion storage aren't read yet.

## Where it runs

`injector plugins <pid>` is one process per client that reads the folder and runs every plugin (`src/injector/src/plugins/`). It is not in the agent, so a plugin that crashes, hangs or fills its memory can't touch the game.

- `injector load` starts it when none is alive, so it comes with the agent whoever loads it. It outlives the loader and exits when the agent unloads, the client closes or another one claims the client.
- It runs from a copy in the temp folder, because a running `injector.exe` can't be replaced by an update on Windows.
- Before starting it, `load` stops its own standard handles from being inherited. The loader reads `injector load` until its output closes, which a child holding it would never let happen.
- `load` can return on the status a previous agent left behind, so starting the process waits for `agent_loaded` in the plugin mapping first.

Each plugin has its own thread and Luau state. A call that takes over 5 s, any error, or more than 128 MB stops that plugin until the next reload, and its panel says why.

## What a plugin may use

Plugins read the game and draw their panel. `PLUGIN_GLOBALS` in `sandbox.rs` is the list of globals they get; every other one is replaced by a function that raises, so a new global is closed to plugins until it is added there. **Never add one that sends input, reads the account's PIN or settings, or reaches the network.** Files outside the plugin's folder can't be required.

## The mapping (`ipc::plugins`)

`AGENT_PLUGINS_<pid>_<protocol>`, created by the agent, with the wake event `AGENT_PLUGINS_WAKE_...` that the agent sets whenever it wrote something.

- The agent writes which plugin is open, how many reloads were asked for, and the ring of presses. The process writes the listing and the open plugin's drawing, both `decode::plugins` types as postcard.
- Every reload has a new `generation`, and a drawing or a press for another one is ignored.
- A press names the drawing it was made on, and the runner keeps the last few drawings' callbacks, so a click on a panel that has just changed still runs what the user saw.
- The agent takes the plugins out of the strip when the process dies.
