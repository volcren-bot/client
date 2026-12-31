--!strict
local Host = require("@volcren/host")
type Widget = Host.Widget
type Loc = Host.Loc
local Chat = require("@volcren/chat")
local Mouse = require("@volcren/mouse")
local Objects = require("@volcren/objects")
local Player = require("@volcren/player")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Obelisk = {}

export type List = {
	group: number,
	title: number,
	title_index: number,
	list: number,
	close: number,
	close_index: number?,
}

Obelisk.LISTS = {
	{ group = 187, title = 0, title_index = 1, list = 3, close = 4 },
	{ group = 947, title = 3, title_index = 3, list = 9, close = 3, close_index = 4 },
} :: { List }
Obelisk.TITLE_TEXT = "Select Obelisk destination"
Obelisk.OBJECT = "Obelisk"
Obelisk.SET = "Set Destination"
Obelisk.TELEPORT = "Teleport to Destination"
Obelisk.ACTIVATE = "Activate"
Obelisk.RANGE = 8
Obelisk.OPEN_TIMEOUT_MS = 5000
Obelisk.CLOSE_TIMEOUT_MS = 3000
Obelisk.POLL_MS = 50
Obelisk.SETTLE_MS = { 250, 500 }
Obelisk.GRID_TIMEOUT_MS = 4000
Obelisk.START_TIMEOUT_MS = 6000

export type Level =
	"Level 13 Wilderness"
	| "Level 19 Wilderness"
	| "Level 27 Wilderness"
	| "Level 35 Wilderness"
	| "Level 44 Wilderness"
	| "Level 50 Wilderness"

Obelisk.Level = table.freeze({
	Level13 = "Level 13 Wilderness",
	Level19 = "Level 19 Wilderness",
	Level27 = "Level 27 Wilderness",
	Level35 = "Level 35 Wilderness",
	Level44 = "Level 44 Wilderness",
	Level50 = "Level 50 Wilderness",
}) :: {
	Level13: "Level 13 Wilderness",
	Level19: "Level 19 Wilderness",
	Level27: "Level 27 Wilderness",
	Level35: "Level 35 Wilderness",
	Level44: "Level 44 Wilderness",
	Level50: "Level 50 Wilderness",
}

export type Destination = {
	name: string,
	row: Widget,
}

function Obelisk.stones(): { Loc }
	local here = Player.position()
	local found: { Loc } = {}
	if here == nil then
		return found
	end
	for _, loc in ipairs(Objects.find(Obelisk.OBJECT) or {}) do
		if Objects.distance(loc, here) <= Obelisk.RANGE then
			table.insert(found, loc)
		end
	end
	table.sort(found, function(a: Loc, b: Loc)
		return Objects.distance(a, here) < Objects.distance(b, here)
	end)
	return found
end

local function open_list(): List?
	for _, list in ipairs(Obelisk.LISTS) do
		if Toplevel.is_open(list.group) then
			for _, child in ipairs(Host.widget_children(list.group, list.title) or {}) do
				if child.index == list.title_index and child.text == Obelisk.TITLE_TEXT then
					return list
				end
			end
		end
	end
	return nil
end

function Obelisk.is_open(): boolean
	return open_list() ~= nil
end

function Obelisk.open(): boolean
	if Obelisk.is_open() then
		return true
	end
	local stone = Obelisk.stones()[1]
	if stone == nil or not Objects.interact(stone, Obelisk.SET) then
		return false
	end
	if not Widgets.wait_for(Obelisk.is_open, Obelisk.OPEN_TIMEOUT_MS, Obelisk.POLL_MS) then
		return false
	end
	Host.sleep(Random.int(Obelisk.SETTLE_MS[1], Obelisk.SETTLE_MS[2]))
	return true
end

function Obelisk.destinations(): { Destination }?
	local list = open_list()
	if list == nil then
		return nil
	end
	local found: { Destination } = {}
	for _, row in ipairs(Host.widget_children(list.group, list.list) or {}) do
		if row.kind == 4 and not row.hidden and row.text ~= nil then
			local name = string.match(Chat.clean(row.text), "^%w+:%s*(.+)$")
			if name ~= nil then
				table.insert(found, { name = name, row = row })
			end
		end
	end
	return found
end

function Obelisk.select(level: Level): boolean
	for _, d in ipairs(Obelisk.destinations() or {}) do
		if string.lower(d.name) == string.lower(level) then
			Mouse.click(d.row)
			return Widgets.wait_for(function()
				return not Obelisk.is_open()
			end, Obelisk.CLOSE_TIMEOUT_MS, Obelisk.POLL_MS)
		end
	end
	return false
end

function Obelisk.close(): boolean
	local list = open_list()
	if list == nil then
		return true
	end
	return Toplevel.close(list.group, function(): Widget?
		if list.close_index == nil then
			local button = Host.widget(list.group, list.close)
			return if button ~= nil and not button.hidden then button else nil
		end
		return Widgets.shown_child(list.group, list.close, list.close_index)
	end)
end

function Obelisk.on_grid(): boolean
	local here = Player.position()
	local stones = Obelisk.stones()
	if here == nil or #stones < 4 then
		return false
	end
	local x1, x2, y1, y2 = math.huge, -math.huge, math.huge, -math.huge
	for _, stone in ipairs(stones) do
		x1 = math.min(x1, stone.x)
		x2 = math.max(x2, stone.x)
		y1 = math.min(y1, stone.y)
		y2 = math.max(y2, stone.y)
	end
	return here.x > x1 and here.x < x2 and here.y > y1 and here.y < y2
end

local function offered(option: string): boolean
	local ids: { number } = {}
	for _, stone in ipairs(Obelisk.stones()) do
		table.insert(ids, stone.id)
	end
	for _, view in ipairs(Host.loc_shown(ids) or {}) do
		for _, action in ipairs(view.actions) do
			if action == option then
				return true
			end
		end
	end
	return false
end

local function start(option: string): boolean
	local stones = Obelisk.stones()
	if #stones < 4 then
		return false
	end
	local x, y = 0, 0
	for _, stone in ipairs(stones) do
		x += stone.x
		y += stone.y
	end
	local centre = { x = x // #stones, y = y // #stones }
	if not Objects.interact(stones[1], option) then
		return false
	end
	local started = Widgets.wait_for(function(): boolean
		return not offered(option)
	end, Obelisk.START_TIMEOUT_MS, Obelisk.POLL_MS)
	if not started then
		return false
	end
	if not Obelisk.on_grid() then
		Walker.walk_tile(centre, Obelisk.GRID_TIMEOUT_MS)
	end
	local here = Player.position()
	local left = here ~= nil and Walker.distance(here, centre) > Obelisk.RANGE
	return left or Obelisk.on_grid()
end

function Obelisk.teleport(): boolean
	return start(Obelisk.TELEPORT)
end

function Obelisk.activate(): boolean
	return start(Obelisk.ACTIVATE)
end

return Obelisk
