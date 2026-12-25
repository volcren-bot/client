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
Makes the value `main.luau` must return. `draw` describes the whole panel each time it is called, from top to bottom: ten times a second while the panel is open, right after a control is used, and never while it is closed. Keep state in locals; the panel shows it on the next `draw`.

`update` is optional and runs about once a game tick even while the panel is closed, so use it to remember what the game only shows for a moment, such as the bank. `interval` sets how often it runs instead, from 100 to 60000 ms.

`paint` is optional too and draws over the game: it gets an empty [Canvas](canvas.md) ten times a second, also while the panel is closed, and what it puts there replaces what was drawn before. Look things up in `update` and only draw in `paint`.

A control's callback gets the new value: whether a checkbox is ticked, the 1-based index of a dropdown's option, a tab or an item in a grid, a slider's whole number, or an edit box's text. `color` is `0xRRGGBB`; on an item in a grid it fills the cell behind it.

- An item shows the picture of the game item `id`, or of the game's sprite `sprite` instead, at 25x25.
- Text is limited to 200 plain ASCII characters, a panel to 200 items, a dropdown to 24 options, tabs to 4 and a grid to 400 items.
- A button's `style` is `"normal"`, `"flat"` (a plain frame like a dropdown's) or `"raised"` (like the arrow of a dropdown or a scroll bar; the text `+` or `-` becomes a drawn sign).
- `edit` is a text box that calls back on every key, with `name` as its hint while it is empty, and holds 64 characters.
- `number` and `spinner` show `name` and a colon beside a box for a whole number and call back when the user leaves it or presses Enter, with the number inside `min` and `max`; a spinner also has - and + buttons. Give the `edit`, `number` and `spinner` boxes of a panel different names, since the name says which one is being typed in.
- `box` frames whatever `draw` adds to the panel, under `title` unless that is empty. With a `height` (100 at least), content that doesn't fit scrolls inside the box, one row at a time, so make the box taller than its tallest control. A box can't hold another box.
- `table` fills the rest of the panel with rows that scroll under a fixed header, so add it last and outside a box. It holds 6 columns, whose `width`s are shares of the panel, and 600 rows; a cell is text or up to 8 coloured pieces. Pressing a header calls `sort` and pressing a row calls `pick`, both with a 1-based index, and the plugin does the sorting and the selecting.
- A long panel scrolls by itself; text doesn't wrap.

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

## Plugin.request

Definition:
```luau
function Plugin.request(request: Request, done: Done)
```
Asks the loader for a web request and returns at once. `done` gets the response later, or nil and what went wrong: the loader isn't open, the host isn't on its HTTP whitelist, or the site can't be reached. A site's error status is still a response, with `ok` false. `data` is the body as a value when it is JSON. `method` is `GET` unless given and `timeout` is in milliseconds. Raises when the manifest has no `consent` text, which the user must agree to before the plugin starts. An answer can take a few seconds, so never ask on every `draw`.

Example:
```luau
local Plugin = require("@volcren/plugin")

Plugin.request({ url = "https://www.togcrowdsourcing.com/worldinfo" }, function(response, problem)
	if response and response.ok then
		print(#response.data)
	else
		print(problem or "the site refused")
	end
end)
```

## Plugin.hop

Definition:
```luau
function Plugin.hop(world: number): (boolean, string?)
```
Hops to a world, or picks it on the login screen. Works only inside a control's callback and raises elsewhere, so a plugin never hops by itself. Returns false and why when a script is running or a hop is under way. True means the hop started; it takes a few seconds and a failure goes to the agent log.

Example:
```luau
local Plugin = require("@volcren/plugin")

return Plugin.new({
	draw = function(panel)
		panel:button("Hop to world 302", function()
			print(Plugin.hop(302))
		end)
	end,
})
```

## Plugin.solve_puzzle

Definition:
```luau
function Plugin.solve_puzzle(): (boolean, string?)
```
Solves the puzzle box or light box that is open, or opens one from the inventory. Like `Plugin.hop` it works only inside a control's callback, and returns false and why when a script is running or another action is under way. True means it started.

Example:
```luau
local Plugin = require("@volcren/plugin")

return Plugin.new({
	draw = function(panel)
		panel:button("Solve puzzle", function()
			print(Plugin.solve_puzzle())
		end)
	end,
})
```

## Plugin.is_acting

Definition:
```luau
function Plugin.is_acting(): boolean
```
Whether a hop or a puzzle that a plugin started is still under way, also when another plugin started it.

Example:
```luau
local Plugin = require("@volcren/plugin")

print(Plugin.is_acting())
```

## Plugin.stop_acting

Definition:
```luau
function Plugin.stop_acting()
```
Stops the hop or the puzzle that is under way, at once. Show a button for it while `Plugin.is_acting()`, because the mouse belongs to the action until it ends.

Example:
```luau
local Plugin = require("@volcren/plugin")

return Plugin.new({
	draw = function(panel)
		if Plugin.is_acting() then
			panel:button("Stop", Plugin.stop_acting)
		end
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
