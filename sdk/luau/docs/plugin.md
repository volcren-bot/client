# Plugin

Builds a plugin: an entry of its own in the client's popout strip, drawn by the game. How plugins are found, run and limited is in the client repo's `docs/plugins.md`; `examples/plugin/` is a complete one.

```luau
local Plugin = require("@volcren/plugin")
```

## Plugin.new

Definition:
```luau
function Plugin.new(definition: Definition): Plugin
```
Makes the value `main.luau` must return. `draw` describes the whole panel each time it is called, from top to bottom: ten times a second while the panel is open, right after a control is used, and never while it is closed. Keep state in locals; the panel shows it on the next `draw`. `update` is optional and runs about once a game tick even while the panel is closed, so use it to remember what the game only shows for a moment, such as the bank.

A control's callback gets the new value: whether a checkbox is ticked, the 1-based index of a dropdown's option, a tab or an item in a grid, or a slider's whole number. `color` is `0xRRGGBB`; on an item in a grid it fills the cell behind it. Text is limited to 200 plain ASCII characters, a panel to 200 items, a dropdown to 24 options, tabs to 4 and a grid to 400 items. A long panel scrolls; text doesn't wrap.

A plugin whose manifest has `settings` gets two tabs, the first named by `title` and the second showing the settings.

Example:
```luau
local Plugin = require("@volcren/plugin")

local presses = 0

return Plugin.new({
	draw = function(panel)
		panel:value("Presses", presses)
		panel:button("Press me", function()
			presses += 1
		end)
	end,
})
```

## Plugin.setting

Definition:
```luau
function Plugin.setting(id: string): Setting
```
The current value of one of the manifest's settings. Read it each time, because the user can change it while the plugin runs. Raises when the manifest has no such setting.

Example:
```luau
local Plugin = require("@volcren/plugin")

if Plugin.setting("inventory") then
	print("The inventory counts too.")
end
```

## Plugin.save

Definition:
```luau
function Plugin.save(name: string, value: any)
```
Keeps a value between sessions, in a file of the plugin's own. `name` is up to 64 of `a-z`, `0-9`, `_` and `-`; `settings` is taken. The value becomes JSON, so a table is either a list or has text keys, and it holds 1 MB at most. All clients share the files: put the account in the name of what belongs to one.

Example:
```luau
local Plugin = require("@volcren/plugin")

Plugin.save("choices", { skill = "Prayer" })
```

## Plugin.load

Definition:
```luau
function Plugin.load(name: string): any
```
What was last saved under `name`, or nil. Check its shape, because an older version of the plugin may have saved it.

Example:
```luau
local Plugin = require("@volcren/plugin")

local saved = Plugin.load("choices")
print(if type(saved) == "table" then saved.skill else "nothing saved")
```
