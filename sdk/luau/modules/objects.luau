--!strict
local Host = require("@volcren/host")
local menu = Host.menu
type Loc = Host.Loc
type MenuEntry = Host.MenuEntry
type NpcModel = Host.NpcModel
type Tile = Host.Tile
local Clickbox = require("@volcren/clickbox")
local Mouse = require("@volcren/mouse")
local Projection = require("@volcren/projection")
local Walker = require("@volcren/walker")
type Clickbox = Clickbox.Clickbox

local Objects = {}

Objects.WALL = 0
Objects.WALL_DECORATION = 1
Objects.GAME_OBJECT = 2
Objects.GROUND_DECORATION = 3

local function label(loc: Loc): string
	return loc.name or tostring(loc.id)
end

local function centre(loc: Loc): (number, number)
	return loc.scene_x * Projection.TILE + loc.size_x * Projection.TILE / 2,
		loc.scene_y * Projection.TILE + loc.size_y * Projection.TILE / 2
end

function Objects.distance(loc: Loc, from: Tile): number
	local dx = math.max(loc.x - from.x, 0, from.x - (loc.x + loc.size_x - 1))
	local dy = math.max(loc.y - from.y, 0, from.y - (loc.y + loc.size_y - 1))
	return math.max(dx, dy)
end

function Objects.find(what: (string | number)?): { Loc }?
	return Host.locs(nil, {
		clickable = true,
		ids = if type(what) == "number" then { what } else nil,
		names = if type(what) == "string" then { what } else nil,
	})
end

function Objects.nearest(what: (string | number)?, from: Tile): Loc?
	local found = Objects.find(what)
	if found == nil then
		return nil
	end
	local best: Loc? = nil
	local best_distance = math.huge
	for _, loc in ipairs(found) do
		local d = Objects.distance(loc, from)
		if d < best_distance then
			best, best_distance = loc, d
		end
	end
	return best
end

function Objects.nearest_with(option: string, among: { Loc }, from: Tile): Loc?
	local ids: { number } = {}
	for i, loc in ipairs(among) do
		ids[i] = loc.id
	end
	local views = if #ids > 0 then Host.loc_shown(ids) else nil
	if views == nil then
		return nil
	end
	local best: Loc? = nil
	local best_distance = math.huge
	for i, loc in ipairs(among) do
		local view = views[i]
		local d = Objects.distance(loc, from)
		if view and table.find(view.actions, option) and d < best_distance then
			best, best_distance = loc, d
		end
	end
	return best
end

function Objects.nearest_of(names: { string | number }, from: { x: number, y: number, plane: number? }): Loc?
	local best: Loc? = nil
	local best_rank = math.huge
	for _, name in names do
		for _, loc in ipairs(Objects.find(name) or {}) do
			local rank = Objects.distance(loc, from) + (if loc.plane == from.plane then 0 else 1000)
			if rank < best_rank then
				best, best_rank = loc, rank
			end
		end
	end
	return best
end

function Objects.model(loc: Loc): NpcModel?
	return (Host.loc_model(loc))
end

function Objects.clickbox(loc: Loc): Clickbox?
	local model = Objects.model(loc)
	if model == nil then
		return nil
	end
	return Clickbox.from_model(model, label(loc))
end

local MENU_LOC = 3

function Objects.owns(loc: Loc, entry: MenuEntry): boolean
	return entry.kind == MENU_LOC and entry.id == loc.id and entry.x == loc.map_x and entry.y == loc.map_y
end

function Objects.hovered(loc: Loc): boolean
	for _, entry in ipairs(menu() or {}) do
		if Objects.owns(loc, entry) then
			return true
		end
	end
	return false
end

function Objects.projected(loc: Loc, at: Tile): Clickbox?
	local centre_x, centre_y = centre(loc)
	local cuboid = Projection.cuboid(centre_x, centre_y, math.max(loc.size_x, loc.size_y), nil, at, nil, nil, loc.view)
	if cuboid == nil then
		return nil
	end
	return Clickbox.from_cuboid(cuboid)
end

local function clickbox_of(loc: Loc): Clickbox.Aim
	local x, y = centre(loc)
	local anchor: Clickbox.Anchor = { x = x, y = y, size = math.max(loc.size_x, loc.size_y), world_view = loc.view }
	return Clickbox.walking(function()
		return Objects.clickbox(loc)
	end, function()
		return anchor
	end, label(loc))
end

local function hovered_by(loc: Loc): () -> boolean
	return function()
		return Objects.hovered(loc)
	end
end

local function owned_by(loc: Loc): (MenuEntry) -> boolean
	return function(entry)
		return Objects.owns(loc, entry)
	end
end

local function tile_of(loc: Loc): () -> Tile?
	local middle = { x = loc.x + (loc.size_x - 1) / 2, y = loc.y + (loc.size_y - 1) / 2 }
	return function()
		return middle
	end
end

function Objects.hover(loc: Loc): boolean
	return Clickbox.hover(clickbox_of(loc), hovered_by(loc), label(loc), tile_of(loc))
end

function Objects.hover_async(loc: Loc, at: Tile?): boolean
	local name = label(loc)
	if at == nil then
		return Clickbox.hover_async(clickbox_of(loc), name)
	end
	return Clickbox.hover_async(function()
		return Objects.projected(loc, at)
	end, name)
end

function Objects.click(loc: Loc, button: Mouse.Button?, spam: number?): boolean
	return Clickbox.click(clickbox_of(loc), hovered_by(loc), label(loc), button, tile_of(loc), spam)
end

local function act_of(loc: Loc): Clickbox.ActTarget
	return {
		model = {
			target = "loc",
			kind = loc.kind,
			scene_x = loc.scene_x,
			scene_y = loc.scene_y,
			view = loc.view,
			id = loc.id,
		},
		entry = { kind = MENU_LOC, id = loc.id, x = loc.map_x, y = loc.map_y },
	}
end

function Objects.interact(
	loc: Loc,
	option: string | { string },
	walk_timeout_ms: (number | false)?,
	face: boolean?,
	spam: number?,
	menu: boolean?
): boolean
	return Clickbox.interact(
		clickbox_of(loc),
		hovered_by(loc),
		label(loc),
		option,
		owned_by(loc),
		if face == false then nil else tile_of(loc),
		walk_timeout_ms,
		spam,
		menu,
		act_of(loc)
	)
end

function Objects.reach(loc: Loc): Host.ReachTarget
	return {
		kind = "loc",
		x = loc.x,
		y = loc.y,
		size_x = loc.size_x,
		size_y = loc.size_y,
		shape = loc.shape,
		rotation = loc.rotation,
	}
end

function Objects.stand_tiles(loc: Loc): { Tile }?
	local me = Host.game_state().position
	if me == nil or (me.plane or 0) ~= loc.plane then
		return nil
	end
	return (Host.reach_tiles(Objects.reach(loc)))
end

function Objects.plain_walk(loc: Loc): boolean
	local stand = Objects.stand_tiles(loc)
	if stand == nil or #stand == 0 then
		return Walker.plain_walk({ x = loc.x, y = loc.y }, 1)
	end
	local me = Walker.position()
	if me == nil then
		return false
	end
	table.sort(stand, function(a: Tile, b: Tile): boolean
		return Walker.distance(me, a) < Walker.distance(me, b)
	end)
	for i = 1, math.min(#stand, Clickbox.STAND_CANDIDATES) do
		if Walker.plain_walk(stand[i], 0) then
			return true
		end
	end
	return false
end

function Objects.approach(loc: Loc, options: string | { string }, opts: Clickbox.Approach?): boolean
	local reach = Objects.reach(loc)
	return Clickbox.approach(
		clickbox_of(loc),
		hovered_by(loc),
		label(loc),
		options,
		owned_by(loc),
		tile_of(loc),
		function()
			return reach
		end,
		opts,
		act_of(loc)
	)
end

return Objects
