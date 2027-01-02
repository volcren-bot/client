# Widgets

Individual interface widgets (buttons, text, sprites, layers), addressed by group and child, written `149:0`.

```luau
local Widgets = require("@volcren/widgets")
```

## Constants

Definition:
```luau
Widgets.LAYER = 0
Widgets.RECTANGLE = 3
Widgets.TEXT = 4
Widgets.SPRITE = 5
Widgets.MODEL = 6
Widgets.CHECKBOX_SPRITE = 1215
Widgets.CLOSE_INDEX = 11
Widgets.CLOSE_MAX_SIZE = 60
```
Widget `kind` values, the first sprite of the checkbox set, and where `close_button` looks and the largest side it accepts in pixels.

## Widgets.child

Definition:
```luau
function Widgets.child(group: number, child: number, index: number): Widget?
```
The created child at `index` under `group:child`, hidden or not, or nil when it's missing. `index` is the client's own, which has gaps, so it isn't the position in `Host.widget_children`.

Example:
```luau
local title = Widgets.child(12, 2, 1)
print(title and title.text)
```

## Widgets.get

Definition:
```luau
function Widgets.get(group: number, child: number): Widget?
```
The widget, nil when not open.

Example:
```luau
local w = Widgets.get(149, 0)
print(w and `{w.width}x{w.height} at {w.x}, {w.y}`)
```

## Widgets.shown_child

Definition:
```luau
function Widgets.shown_child(group: number, child: number, index: number): Widget?
```
The created child at `index` under `group:child`, or nil when it's missing or hidden.

Example:
```luau
print(Widgets.shown_child(12, 2, 11))
```

## Widgets.close_button

Definition:
```luau
function Widgets.close_button(group: number, frame: number): Widget?
```
The close button of a window whose title bar is the component `frame`, as the bank and shops have it. Nil when it's missing, hidden or larger than `CLOSE_MAX_SIZE`, so a layout change can't turn closing into a click somewhere else.

Example:
```luau
print(Widgets.close_button(12, 2))
```

## Widgets.is_open

Definition:
```luau
function Widgets.is_open(group: number, child: number): boolean
```
Whether the widget exists.

Example:
```luau
print(Widgets.is_open(149, 0))
```

## Widgets.center

Definition:
```luau
function Widgets.center(w: Area): (number, number)
```
Centre `x, y` of an area.

Example:
```luau
print(Widgets.center({ x = 100, y = 100, width = 40, height = 20 })) -- 120 110
```

## Widgets.contains

Definition:
```luau
function Widgets.contains(w: Area, x: number, y: number): boolean
```
Whether the point is inside the area.

Example:
```luau
print(Widgets.contains({ x = 100, y = 100, width = 40, height = 20 }, 110, 105)) -- true
```

## Widgets.click

Definition:
```luau
function Widgets.click(group: number, child: number, button: Button?): boolean
```
Clicks a random point inside the widget; `false` when not open.

Example:
```luau
print(Widgets.click(149, 0))
```

## Widgets.click_async

Definition:
```luau
function Widgets.click_async(group: number, child: number, button: Button?): boolean
```
`Widgets.click` queued as async input; returns at once.

Example:
```luau
print(Widgets.click_async(149, 0))
```

## Widgets.checkbox

Definition:
```luau
function Widgets.checkbox(w: Widget): string?
```
`"unticked"`, `"crossed"` or `"ticked"`; nil when the widget isn't a checkbox sprite.

Example:
```luau
local w = Widgets.get(149, 0)
print(w and Widgets.checkbox(w))
```

## Widgets.wait_until

Definition:
```luau
function Widgets.wait_until(check: () -> boolean, timeout_ms: number, interval_ms: number?): boolean
```
Polls `check` every `interval_ms` (default 50) until true. The timeout counts summed sleeps, not clock time, and `check` runs once more when it's reached.

Example:
```luau
print(Widgets.wait_until(function()
	return Widgets.is_open(149, 0)
end, 1200))
```

## Widgets.wait_for

Definition:
```luau
function Widgets.wait_for(check: () -> boolean, timeout_ms: number, poll_ms: number): boolean
```
Polls `check` every `poll_ms` until true or `timeout_ms` of clock time passes; always runs at least once, and once after the deadline's last sleep.

Example:
```luau
print(Widgets.wait_for(function()
	return Widgets.is_open(149, 0)
end, 1200, 50))
```

## Widgets.wait_gone

Definition:
```luau
function Widgets.wait_gone(is_open: () -> boolean, timeout_ms: number, poll_ms: number): boolean
```
`Widgets.wait_for` until `is_open` is false. True when it closed in time.

Example:
```luau
local Obelisk = require("@volcren/obelisk")

print(Widgets.wait_gone(Obelisk.is_open, 3000, 50))
```

## Widgets.wait_within

Definition:
```luau
function Widgets.wait_within(check: () -> boolean, timeout_ms: number, poll_ms: number): boolean
```
Like `wait_for` but checks the clock before each call, so nothing runs after the deadline and a 0 timeout checks nothing.

Example:
```luau
print(Widgets.wait_within(function()
	return Widgets.is_open(149, 0)
end, 1200, 50))
```

## Widgets.scroll_to

Definition:
```luau
export type ScrollList<T> = {
	view: () -> Widget?,
	find: () -> T?,
	area: (found: T) -> Area,
	notches: (pixels: number) -> number,
	pause: { number },
	tries: number,
}
function Widgets.scroll_to<T>(list: ScrollList<T>): T?
```
Turns the mouse wheel over `view` until the row `find` gives is fully inside it, and returns the row as last found. `view` and `find` are read again after every scroll, `area` is the row's place on screen, `notches` is how far to scroll for the pixels still missing, and `pause` is the random wait in ms after each scroll. Nil when `view` or the row is gone, when a scroll didn't move the row (the list is at its end), or after `tries` scrolls.

The wheel pattern is part of how a list looks used, so each list passes its own `notches` and `pause`: `Widgets.notches` for one that scrolls as far as it needs, or a random number of notches.

Example:
```luau
local Biometrics = require("@volcren/biometrics")

local row = Widgets.scroll_to({
	view = function()
		return Widgets.get(Nexus.GROUP, Nexus.VIEW)
	end,
	find = function()
		return Nexus.find("Barrows")
	end,
	area = function(found: Nexus.Destination)
		return found.area
	end,
	notches = function()
		return Biometrics.random_mode_integer(2, 1, 3)
	end,
	pause = { 80, 250 },
	tries = 30,
})
```

## Widgets.notches

Definition:
```luau
function Widgets.notches(notch_pixels: number, most: number): (pixels: number) -> number
```
A `notches` for `Widgets.scroll_to`: as many as the missing pixels take at `notch_pixels` each, from 1 to `most`.

Example:
```luau
print(Widgets.notches(79, 3)(120)) -- 2
```

## Widgets.names

Definition:
```luau
function Widgets.names<T>(list: { T & { name: string } }): { string }
```
The `name` of each item, in the same order.

Example:
```luau
local Jewellerybox = require("@volcren/jewellerybox")

print(table.concat(Widgets.names(Jewellerybox.destinations() or {}), ", "))
```

## Widgets.find_by_name

Definition:
```luau
function Widgets.find_by_name<T>(list: { T }, name: string, name_of: (T) -> string?): T?
```
Finds the item whose name equals `name`, ignoring case. Without an exact match it returns the only item whose name contains `name` or is contained in it, and nil when several do. Items whose `name_of` is nil are skipped.

Example:
```luau
local d = Widgets.find_by_name(Spirittree.destinations() or {}, "grand", function(d)
	return d.name
end)
print(d and d.name)
```
