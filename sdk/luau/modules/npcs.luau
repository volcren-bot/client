--!strict
local Host = require("@volcren/host")
local npcs = Host.npcs
type Npc = Host.Npc
type MenuEntry = Host.MenuEntry
type NpcModel = Host.NpcModel
type Tile = Host.Tile
local Geometry = require("@volcren/geometry")
type Point = Geometry.Point
local Clickbox = require("@volcren/clickbox")
local Log = require("@volcren/log")
local Mouse = require("@volcren/mouse")
local Players = require("@volcren/players")
local Projection = require("@volcren/projection")
local Random = require("@volcren/random")
local SafeSpot = require("@volcren/safespot")
local SettingsSide = require("@volcren/settings_side")
local Walker = require("@volcren/walker")
type Clickbox = Clickbox.Clickbox
local Npcs = {}

Npcs.SIGHT_TILES = 2
Npcs.SIGHT_TRIES = 3
Npcs.RESPONSE_MS = 3000
Npcs.RESPONSE_POLL_MS = 100
Npcs.RETRY_MS = { 600, 1500 }
Npcs.CANT_REACH = "i can't reach that"
Npcs.ANSWER_KINDS = { 0, 28, 114 }

local function lazy(path: string): any
	return (require :: any)(path)
end

function Npcs.clean_name(name: string): string
	return (string.gsub(name, "<[^>]*>", ""))
end

local function matches(npc: Npc, what: string | number): boolean
	if type(what) == "number" then
		return npc.id == what
	end
	return string.lower(Npcs.clean_name(npc.name)) == string.lower(what)
end

function Npcs.options(id: number): { string }?
	local found = Host.npc_actions({ id })
	if found == nil then
		return nil
	end
	return found[id] or {}
end

Npcs.PRAYER_ICONS = 440
Npcs.PRAYER_SPRITES = table.freeze({ [0] = "melee", [1] = "ranged", [2] = "magic" })

function Npcs.overhead(npc: Npc): string?
	for _, icon in ipairs(npc.head_icons or {}) do
		if icon.archive == Npcs.PRAYER_ICONS then
			return Npcs.PRAYER_SPRITES[icon.sprite]
		end
	end
	return nil
end

function Npcs.distance(a: Tile, b: Tile): number
	return math.max(math.abs(a.x - b.x), math.abs(a.y - b.y))
end

function Npcs.find(what: (string | number)?): { Npc }?
	local all = npcs()
	if all == nil then
		return nil
	end
	if what == nil then
		return all
	end
	local found: { Npc } = {}
	for _, npc in ipairs(all) do
		if matches(npc, what) then
			table.insert(found, npc)
		end
	end
	return found
end

function Npcs.nearest(what: (string | number)?, from: Tile): Npc?
	local found = Npcs.find(what)
	if found == nil then
		return nil
	end
	local best: Npc? = nil
	local best_distance = math.huge
	for _, npc in ipairs(found) do
		local d = Npcs.distance(npc, from)
		if not npc.dead and d < best_distance then
			best, best_distance = npc, d
		end
	end
	return best
end

function Npcs.nearest_with(option: string, from: Tile, range: number?): Npc?
	local near: { Npc } = {}
	for _, npc in ipairs(npcs() or {}) do
		if Npcs.distance(npc, from) <= (range or math.huge) then
			table.insert(near, npc)
		end
	end
	table.sort(near, function(a: Npc, b: Npc): boolean
		return Npcs.distance(a, from) < Npcs.distance(b, from)
	end)
	for _, npc in ipairs(near) do
		if table.find(Npcs.options(npc.id) or {}, option) then
			return npc
		end
	end
	return nil
end

function Npcs.refresh(npc: Npc): Npc?
	local all = npcs()
	if all == nil then
		return nil
	end
	for _, other in ipairs(all) do
		if other.index == npc.index and other.view == npc.view then
			return other
		end
	end
	return nil
end

function Npcs.model(npc: Npc): NpcModel?
	return (Host.npc_model(npc.index, npc.view))
end

function Npcs.clickbox(npc: Npc): Clickbox?
	local model = Npcs.model(npc)
	if model == nil then
		return nil
	end
	return Clickbox.from_model(model, npc.name)
end

function Npcs.target(npc: Npc): Point?
	local box = Npcs.clickbox(npc)
	if box == nil then
		return nil
	end
	return (Clickbox.target(box, npc.name))
end

local MENU_NPC = 2

function Npcs.owns(npc: Npc, entry: MenuEntry): boolean
	return entry.kind == MENU_NPC and entry.index == npc.index
end

function Npcs.hovered(npc: Npc): boolean
	for _, entry in ipairs(Host.menu() or {}) do
		if Npcs.owns(npc, entry) then
			return true
		end
	end
	return false
end

function Npcs.projected(npc: Npc, at: Tile): Clickbox?
	local cuboid = Projection.cuboid(npc.local_x, npc.local_y, 1, nil, at, nil, nil, npc.view)
	if cuboid == nil then
		return nil
	end
	return Clickbox.from_cuboid(cuboid)
end

local function drawn_on_tile(npc: Npc): Clickbox?
	local now = Npcs.refresh(npc)
	if now == nil then
		return nil
	end
	for _, player in ipairs(Players.find() or {}) do
		local box = if player.x == now.x and player.y == now.y then Players.clickbox(player) else nil
		if box then
			return box
		end
	end
	for _, other in ipairs(npcs() or {}) do
		local shares = other.index ~= now.index and other.view == now.view and other.x == now.x and other.y == now.y
		local box = if shares then Npcs.clickbox(other) else nil
		if box then
			return box
		end
	end
	return nil
end

local function menu_clickbox(npc: Npc): Clickbox?
	local own = Npcs.clickbox(npc)
	if own then
		return own
	end
	local cover = drawn_on_tile(npc)
	if cover == nil then
		return Npcs.clickbox(npc)
	end
	cover.stand_in = true
	return cover
end

local function clickbox_of(npc: Npc): Clickbox.Aim
	return Clickbox.walking(function()
		return menu_clickbox(npc)
	end, function()
		local now = Npcs.refresh(npc)
		return if now then { x = now.local_x, y = now.local_y, world_view = now.view } else nil
	end, npc.name)
end

local function hovered_by(npc: Npc): () -> boolean
	return function()
		return Npcs.hovered(npc)
	end
end

local function owned_by(npc: Npc): (MenuEntry) -> boolean
	return function(entry)
		return Npcs.owns(npc, entry)
	end
end

local function tile_of(npc: Npc): () -> Tile?
	return function()
		local now = Npcs.refresh(npc)
		return if now then { x = now.x, y = now.y } else nil
	end
end

function Npcs.hover(npc: Npc): boolean
	return Clickbox.hover(clickbox_of(npc), hovered_by(npc), npc.name, tile_of(npc))
end

function Npcs.hover_async(npc: Npc, at: Tile?): boolean
	if at == nil then
		return Clickbox.hover_async(clickbox_of(npc), npc.name)
	end
	return Clickbox.hover_async(function()
		return Npcs.projected(npc, at)
	end, npc.name)
end

function Npcs.click(npc: Npc, button: Mouse.Button?, spam: number?): boolean
	return Clickbox.click(clickbox_of(npc), hovered_by(npc), npc.name, button, tile_of(npc), spam)
end

local function act_of(npc: Npc): Clickbox.ActTarget
	return {
		model = { target = "npc", index = npc.index, view = npc.view },
		entry = { kind = MENU_NPC, index = npc.index },
	}
end

local function attacks(options: string | { string }): boolean
	return if type(options) == "string" then options == "Attack" else table.find(options, "Attack") ~= nil
end

local function can_pick(npc: Npc, options: string | { string }): boolean
	if not attacks(options) then
		return true
	end
	local now = Npcs.refresh(npc)
	return now ~= nil and not now.dead and SettingsSide.show_npc_attack()
end

function Npcs.interact(
	npc: Npc,
	option: string | { string },
	walk_timeout_ms: (number | false)?,
	spam: number?
): boolean
	if not can_pick(npc, option) then
		return false
	end
	return Clickbox.interact(
		clickbox_of(npc),
		hovered_by(npc),
		npc.name,
		option,
		owned_by(npc),
		tile_of(npc),
		walk_timeout_ms,
		spam,
		nil,
		act_of(npc)
	)
end

function Npcs.reach(npc: Npc, size: number?): Host.ReachTarget
	local n = size or SafeSpot.size(npc)
	local at = SafeSpot.chaser(npc, n)
	return { kind = "npc", x = at.x, y = at.y, size = n }
end

local function nearest_walkable(tiles: { Tile }, me: Tile): boolean
	table.sort(tiles, function(a: Tile, b: Tile): boolean
		return Walker.distance(me, a) < Walker.distance(me, b)
	end)
	for i = 1, math.min(#tiles, Clickbox.STAND_CANDIDATES) do
		local plan = Walker.plan(tiles[i], nil, { near = 0 })
		if plan and plan.reached then
			return true
		end
	end
	return false
end

function Npcs.sight_tiles(npc: Npc, size: number?): { Tile }
	local CombatSafeSpot = lazy("@volcren/combat_safespot")
	local n = size or SafeSpot.size(npc)
	local at = SafeSpot.chaser(npc, n)
	local r = Npcs.SIGHT_TILES
	local tiles: { Tile } = {}
	local grid = SafeSpot.grid({ x1 = at.x - r, y1 = at.y - r, x2 = at.x + n - 1 + r, y2 = at.y + n - 1 + r })
	if grid == nil then
		return tiles
	end
	for x = at.x - r, at.x + n - 1 + r do
		for y = at.y - r, at.y + n - 1 + r do
			local free = bit32.band(SafeSpot.flags(grid, x, y), SafeSpot.FLAG.BLOCKED) == 0
			if free and CombatSafeSpot.can_attack(grid, { x = x, y = y }, at, r) then
				table.insert(tiles, { x = x, y = y })
			end
		end
	end
	return tiles
end

local function across(npc: Npc, size: number): { Tile }?
	local me = Walker.position()
	if me == nil then
		return nil
	end
	local target = Npcs.reach(npc, size)
	local route = Host.reach_route({ x = me.x, y = me.y }, target)
	if route == nil or route.reached or nearest_walkable(Host.reach_tiles(target) or {}, me) then
		return nil
	end
	local tiles = Npcs.sight_tiles(npc, size)
	return if nearest_walkable(tiles, me) then tiles else nil
end

local function open_groups(): { [number]: boolean }
	local groups: { [number]: boolean } = {}
	for _, s in ipairs(Host.sub_interfaces() or {}) do
		groups[s.group] = true
	end
	return groups
end

local function last_message(): number
	local all = Host.chat_messages()
	return if all and #all > 0 then all[#all].uid else -1
end

type Before = { groups: { [number]: boolean }, message: number, facing: number }

local function answered(npc: Npc, before: Before): boolean
	for group in open_groups() do
		if not before.groups[group] then
			return true
		end
	end
	local now = Npcs.refresh(npc)
	local me = Players.me()
	if now and me and now.interacting_player == me.index and before.facing ~= me.index then
		return true
	end
	for _, m in ipairs(Host.chat_messages() or {}) do
		if
			m.uid > before.message
			and table.find(Npcs.ANSWER_KINDS, m.kind) ~= nil
			and string.find(string.lower(m.text), Npcs.CANT_REACH, 1, true) == nil
		then
			return true
		end
	end
	return false
end

local function wait_answer(npc: Npc, before: Before): boolean
	local deadline = Host.time() + Npcs.RESPONSE_MS
	while Host.time() < deadline do
		if answered(npc, before) then
			return true
		end
		Host.sleep(Npcs.RESPONSE_POLL_MS)
	end
	return false
end

function Npcs.approach(npc: Npc, options: string | { string }, opts: Clickbox.Approach?): boolean
	if not can_pick(npc, options) then
		return false
	end
	local size = SafeSpot.size(npc)
	local function approach(o: Clickbox.Approach?): boolean
		return Clickbox.approach(
			clickbox_of(npc),
			hovered_by(npc),
			npc.name,
			options,
			owned_by(npc),
			tile_of(npc),
			function()
				local now = Npcs.refresh(npc)
				return if now then Npcs.reach(now, size) else nil
			end,
			o,
			act_of(npc)
		)
	end
	if attacks(options) or (opts and opts.stand) then
		return approach(opts)
	end
	for try = 1, Npcs.SIGHT_TRIES do
		local now = Npcs.refresh(npc)
		if now == nil then
			return false
		end
		local stand = across(now, size)
		if stand == nil then
			return approach(opts)
		end
		local o: Clickbox.Approach = if opts then table.clone(opts) else {}
		o.stand = stand
		o.arrive_ms = o.arrive_ms or nil
		local before: Before = { groups = open_groups(), message = last_message(), facing = now.interacting_player }
		if not approach(o) then
			return false
		end
		if wait_answer(npc, before) then
			return true
		end
		Log.log("Npcs", `{npc.name} didn't answer across what is between us ({try} of {Npcs.SIGHT_TRIES})`)
		if try < Npcs.SIGHT_TRIES then
			Random.sleep(Npcs.RETRY_MS[1], Npcs.RETRY_MS[2])
		end
	end
	local what = if type(options) == "string" then options else table.concat(options, "/")
	error(
		`{what} on {npc.name} at {npc.x}, {npc.y} did nothing {Npcs.SIGHT_TRIES} times: it can't be used from here`,
		2
	)
end

return Npcs
