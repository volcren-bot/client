# Canvas

A list of drawings for the agent to show over the game. A side-loaded plugin gets one in `paint` ([Plugin](plugin.md)), and [DebugDraw](debug_draw.md) uses one for a script's debug layers.

Drawings on tiles (`outline`, `line`, `label`, `loc`) are placed by the agent on every frame, so they stay put while the camera moves, and they hide under game interfaces. The `screen_` ones are at pixels, as [Widgets](widgets.md) gives them, and show over interfaces. Later drawings cover earlier ones, and the screen ones cover the world. Colors come from [Draw](draw.md); `a` makes them see-through.

## Canvas.new

Definition:
```luau
function Canvas.new(): Canvas
```
An empty canvas. `canvas.shapes` is what `Host.debug_shapes` takes. `outline` draws the border around a group of tiles, `line` joins two tiles, `label` is text above one, and `loc` outlines a scene object from `Host.locs`, its model with `faces` and its silhouette with `hull`; at most 16 of those. On the screen, `screen_fill` fills a shape whose corners all point outwards, `screen_polygon` and `screen_box` draw a border, `screen_circle` is filled, `screen_arrow` fills an arrow with a black border from `from` to its tip at `to`, and `screen_label` is text whose bottom left, or bottom middle when `centered`, is at `at`. A border is 1 to 16 pixels wide, 1 unless given.

Example:
```luau
local Draw = require("@volcren/draw")
local Player = require("@volcren/player")
local Plugin = require("@volcren/plugin")

return Plugin.new({
	draw = function(panel)
		panel:label("Marks the tile you are on.")
	end,
	paint = function(canvas)
		local here = Player.position()
		if here then
			canvas:outline({ here }, Draw.CYAN, 2)
			canvas:label(here, "You", Draw.WHITE)
		end
		canvas:screen_arrow({ x = 100, y = 200 }, { x = 100, y = 260 }, Draw.YELLOW)
	end,
})
```
