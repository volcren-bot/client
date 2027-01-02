--!strict
local Host = require("@volcren/host")
local sleep = Host.sleep
local time = Host.time
local widget = Host.widget
type Widget = Host.Widget
local Chat = require("@volcren/chat")
local Mouse = require("@volcren/mouse")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")

local Ates = {}

Ates.GROUP = 879
Ates.FIRST_PLACE = 28
Ates.LAST_PLACE = 33
Ates.CLOSE = 34
Ates.OPTION = "Teleport-to"
Ates.HOVER_TIMEOUT_MS = 800
Ates.CLOSE_TIMEOUT_MS = 3000
Ates.POLL_MS = 50
Ates.SETTLE_MS = 150

export type Destination = {
	name: string,
	number: number,
	icon: Widget,
}

function Ates.is_open(): boolean
	return Toplevel.is_open(Ates.GROUP)
end

local function destination(child: number): Destination?
	local place = widget(Ates.GROUP, child)
	if place == nil or place.hidden or place.action ~= Ates.OPTION then
		return nil
	end
	local label: string? = nil
	local icon: Widget? = nil
	for _, part in ipairs(Host.widget_children(Ates.GROUP, child) or {}) do
		local text = part.text
		if part.hidden then
			continue
		elseif text ~= nil and text ~= "" then
			label = Chat.clean(text)
		else
			icon = part
		end
	end
	if label == nil or icon == nil then
		return nil
	end
	local number, name = string.match(label, "^(%d+):%s*(.+)$")
	if number == nil or name == nil then
		return nil
	end
	return { name = name, number = tonumber(number) :: number, icon = icon :: Widget }
end

function Ates.destinations(): { Destination }?
	if not Ates.is_open() then
		return nil
	end
	local found: { Destination } = {}
	for child = Ates.FIRST_PLACE, Ates.LAST_PLACE do
		local d = destination(child)
		if d ~= nil then
			table.insert(found, d)
		end
	end
	table.sort(found, function(a: Destination, b: Destination)
		return a.number < b.number
	end)
	return found
end

function Ates.find(name: string): Destination?
	local wanted = string.lower(name)
	local match: Destination? = nil
	for _, d in ipairs(Ates.destinations() or {}) do
		if string.find(string.lower(d.name), wanted, 1, true) ~= nil then
			if match ~= nil then
				return nil
			end
			match = d
		end
	end
	return match
end

local function hovered(name: string): boolean
	local wanted = string.lower(name)
	local deadline = time() + Ates.HOVER_TIMEOUT_MS
	while true do
		for _, entry in ipairs(Host.menu() or {}) do
			if entry.option == Ates.OPTION then
				return string.lower(Chat.clean(entry.target or "")) == wanted
			end
		end
		if time() >= deadline then
			return false
		end
		sleep(Ates.POLL_MS)
	end
end

function Ates.select(name: string): boolean
	local d = Ates.find(name)
	if d == nil then
		return false
	end
	Mouse.move(d.icon)
	sleep(Ates.SETTLE_MS)
	if not hovered(d.name) then
		return false
	end
	Mouse.click()
	return Widgets.wait_gone(Ates.is_open, Ates.CLOSE_TIMEOUT_MS, Ates.POLL_MS)
end

function Ates.close_button(): Widget?
	local button = widget(Ates.GROUP, Ates.CLOSE)
	return if button == nil or button.hidden then nil else button
end

function Ates.close(key_probability: number?): boolean
	return Toplevel.close(Ates.GROUP, Ates.close_button, Toplevel.escape_chance(key_probability))
end

return Ates
