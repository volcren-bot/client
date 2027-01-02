--!strict
local Host = require("@volcren/host")
type Loc = Host.Loc
local ListMenu = require("@volcren/list_menu")
local Objects = require("@volcren/objects")
local Player = require("@volcren/player")
local Random = require("@volcren/random")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Obelisk = {}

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

export type Destination = ListMenu.Destination

local menu = ListMenu.new(function(title: string): boolean
	return title == Obelisk.TITLE_TEXT
end)

Obelisk.is_open = menu.is_open
Obelisk.destinations = menu.destinations
Obelisk.close = menu.close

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

function Obelisk.select(level: Level): boolean
	for _, d in ipairs(Obelisk.destinations() or {}) do
		if string.lower(d.name) == string.lower(level) then
			return ListMenu.click(menu, d, Obelisk.CLOSE_TIMEOUT_MS)
		end
	end
	return false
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
