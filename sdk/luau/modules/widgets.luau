--!strict
local Host = require("@volcren/host")
local widget = Host.widget
local sleep = Host.sleep
local time = Host.time
type Widget = Host.Widget
type Area = Host.Area
local Mouse = require("@volcren/mouse")
type Button = Mouse.Button
local Random = require("@volcren/random")

export type ScrollList<T> = {
	view: () -> Widget?,
	find: () -> T?,
	area: (found: T) -> Area,
	notches: (pixels: number) -> number,
	pause: { number },
	tries: number,
}

local Widgets = {}

Widgets.LAYER = 0
Widgets.RECTANGLE = 3
Widgets.TEXT = 4
Widgets.SPRITE = 5
Widgets.MODEL = 6

Widgets.CHECKBOX_SPRITE = 1215
Widgets.CLOSE_INDEX = 11
Widgets.CLOSE_MAX_SIZE = 60
local CHECKBOX_STATES = { "unticked", "crossed", "ticked" }

function Widgets.get(group: number, child: number): Widget?
	return widget(group, child)
end

function Widgets.child(group: number, child: number, index: number): Widget?
	for _, k in ipairs(Host.widget_children(group, child) or {}) do
		if k.index == index then
			return k
		end
	end
	return nil
end

function Widgets.shown_child(group: number, child: number, index: number): Widget?
	local w = Widgets.child(group, child, index)
	return if w == nil or w.hidden then nil else w
end

function Widgets.close_button(group: number, frame: number): Widget?
	local w = Widgets.shown_child(group, frame, Widgets.CLOSE_INDEX)
	if w == nil or w.width > Widgets.CLOSE_MAX_SIZE or w.height > Widgets.CLOSE_MAX_SIZE then
		return nil
	end
	return w
end

function Widgets.is_open(group: number, child: number): boolean
	local w = widget(group, child)
	return w ~= nil
end

function Widgets.center(w: Area): (number, number)
	return w.x + w.width // 2, w.y + w.height // 2
end

function Widgets.contains(w: Area, x: number, y: number): boolean
	return x >= w.x and y >= w.y and x < w.x + w.width and y < w.y + w.height
end

function Widgets.click(group: number, child: number, button: Button?): boolean
	local w = widget(group, child)
	if w == nil then
		return false
	end
	Mouse.click(w, button)
	return true
end

function Widgets.click_async(group: number, child: number, button: Button?): boolean
	local w = widget(group, child)
	if w == nil then
		return false
	end
	return Mouse.click_async(w, button)
end

function Widgets.checkbox(w: Widget): string?
	if w.sprite == -1 then
		return nil
	end
	local frame = w.sprite - Widgets.CHECKBOX_SPRITE
	if frame < 0 or frame > 5 then
		return nil
	end
	return CHECKBOX_STATES[frame % 3 + 1]
end

function Widgets.wait_until(check: () -> boolean, timeout_ms: number, interval_ms: number?): boolean
	local interval = interval_ms or 50
	local waited = 0
	while true do
		if check() then
			return true
		end
		if waited >= timeout_ms then
			return false
		end
		sleep(interval)
		waited += interval
	end
end

function Widgets.wait_for(check: () -> boolean, timeout_ms: number, poll_ms: number): boolean
	local deadline = time() + timeout_ms
	while true do
		if check() then
			return true
		end
		if time() >= deadline then
			return false
		end
		sleep(poll_ms)
	end
end

function Widgets.wait_gone(is_open: () -> boolean, timeout_ms: number, poll_ms: number): boolean
	return Widgets.wait_for(function(): boolean
		return not is_open()
	end, timeout_ms, poll_ms)
end

function Widgets.wait_within(check: () -> boolean, timeout_ms: number, poll_ms: number): boolean
	local deadline = time() + timeout_ms
	while time() < deadline do
		if check() then
			return true
		end
		sleep(poll_ms)
	end
	return false
end

function Widgets.scroll_to<T>(list: ScrollList<T>): T?
	local last: number? = nil
	for _ = 1, list.tries do
		local view = list.view()
		local found = list.find()
		if view == nil or found == nil then
			return nil
		end
		local row = list.area(found)
		local above = view.y - row.y
		local below = row.y + row.height - (view.y + view.height)
		if above <= 0 and below <= 0 then
			return found
		end
		if last == row.y then
			return nil
		end
		last = row.y
		local down = above < 0
		Mouse.scroll(list.notches(if down then below else above), down, view)
		Random.sleep(list.pause[1], list.pause[2])
	end
	return nil
end

function Widgets.notches(notch_pixels: number, most: number): (pixels: number) -> number
	return function(pixels: number): number
		return math.clamp(math.ceil(pixels / notch_pixels), 1, most)
	end
end

function Widgets.names<T>(list: { T & { name: string } }): { string }
	local names: { string } = {}
	for i, item in ipairs(list) do
		names[i] = item.name
	end
	return names
end

function Widgets.find_by_name<T>(list: { T }, name: string, name_of: (T) -> string?): T?
	local wanted = string.lower(name)
	local loose: T? = nil
	local loose_count = 0
	for _, item in ipairs(list) do
		local have = name_of(item)
		if have ~= nil then
			have = string.lower(have)
			if have == wanted then
				return item
			elseif string.find(have, wanted, 1, true) or string.find(wanted, have, 1, true) then
				loose = item
				loose_count += 1
			end
		end
	end
	return if loose_count == 1 then loose else nil
end

return Widgets
