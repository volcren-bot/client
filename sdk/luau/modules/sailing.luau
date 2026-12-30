--!strict
local Camera = require("@volcren/camera")
local Chat = require("@volcren/chat")
local ChatOptions = require("@volcren/chat_options")
local DebugDraw = require("@volcren/debug_draw")
local Draw = require("@volcren/draw")
local Geometry = require("@volcren/geometry")
local Host = require("@volcren/host")
local Interact = require("@volcren/interact")
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Mouse = require("@volcren/mouse")
local Npcs = require("@volcren/npcs")
local Objects = require("@volcren/objects")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")
type Tile = Host.Tile
type Widget = Host.Widget
export type Boat = Host.Boat

export type Hazard = {
	name: string,
	ids: { number },
	radius: number,
	resist: number?,
	need: number,
	upgrade: string?,
}

export type SailOptions = {
	arrive: number?,
	within: Host.Corners?,
	timeout_ms: number?,
	underway: (() -> ())?,
	stop: boolean?,
	avoid: (() -> { Host.Danger })?,
	done: ((boat: Host.Boat) -> boolean)?,
}

local Sailing = {}

Sailing.ABOARD_VARBIT = Camera.ABOARD_VARBIT
Sailing.AT_HELM_VARBIT = 19205
Sailing.MODE_VARBIT = 19175
Sailing.TRIM_WINDOW_VARBIT = 19111
Sailing.SPEED_BOOST_VARBIT = 19112
Sailing.STOPPED = 0
Sailing.SLOW = 1
Sailing.SAILING = 2
Sailing.REVERSING = 3
Sailing.HELM = "Helm"
Sailing.SAILS = "Sails"
Sailing.TRIM = "Trim"
Sailing.NAVIGATE = "Navigate"
Sailing.SET_HEADING = "Set heading"
Sailing.CANCEL = "Cancel"
Sailing.SET_SAILS = "Set sails"
Sailing.UNSET_SAILS = "Un-set sails"
Sailing.STOP_BOAT = "Stop boat"
Sailing.REVERSE = "Reverse"
Sailing.RAISE_SPEED = "Raise speed"
Sailing.LOWER_SPEED = "Lower speed"
Sailing.LEADS_TO = {
	[Sailing.SET_SAILS] = Sailing.SAILING,
	[Sailing.UNSET_SAILS] = Sailing.STOPPED,
	[Sailing.STOP_BOAT] = Sailing.STOPPED,
	[Sailing.REVERSE] = Sailing.REVERSING,
	[Sailing.RAISE_SPEED] = Sailing.SAILING,
	[Sailing.LOWER_SPEED] = Sailing.SLOW,
}
Sailing.HEADINGS = 2048
Sailing.DIRECTIONS = 16
Sailing.TILE = 128
Sailing.AIM_TILES = { 24, 20, 16, 13, 10, 8, 6, 4, 2, 1 }
Sailing.AIM_JITTER = 2
Sailing.AIM_MARGIN = 0.7
Sailing.AIM_SIDES = { 0, 1, -1, 2, -2 }
Sailing.AIM_CLEAR_TILES = 6
Sailing.AIM_ZOOM = 300
Sailing.ZOOM_PERCENT = { 0, 15 }
Sailing.FACE_MS = { 2500, 6000 }
Sailing.ARRIVE = 3
Sailing.LOOKAHEAD = 6
Sailing.DRIFT_TILES = { 2, 4 }
Sailing.REJOIN_TILES = 1
Sailing.TICK_MS = 600
Sailing.REACTION_MS = 600
Sailing.FULL_SPEED = 4
Sailing.SLOW_SPEED = 1.6
Sailing.SLOW_GOAL_TILES = 10
Sailing.BRAKE_TILES = 4
Sailing.MAX_LEAD_TILES = 24
Sailing.TURN_BACK = 6
Sailing.SEGMENTS_AHEAD = 8
Sailing.COAST_S = 1.1
Sailing.OVERSHOOT_TILES = 2
Sailing.STUCK_MS = 3600
Sailing.STUCK_TILES = 0.5
Sailing.BERTH_TILES = 3
Sailing.LEAVE_MS = 30000
Sailing.REVERSE_MS = 2400
Sailing.BLOCKED_MS = 1800
Sailing.BACK_TILES = 12
Sailing.CLEAR_LEG_TILES = 2
Sailing.HULL_STEP = 0.5
Sailing.HULL_SLACK = 0.1
Sailing.SAIL_TIMEOUT_MS = 600000
Sailing.WAIT_MS = 2400
Sailing.HELM_MS = 6000
Sailing.POLL_MS = 120
Sailing.ATTEMPTS = 3
Sailing.TRIM_REACTION_MS = { 300, 1800 }
Sailing.SHARK_TILES = 6
Sailing.KRAKEN_SENSE = 10
Sailing.KRAKEN_RANGE = 12
Sailing.ATTACK_TARGET_TILES = 4
Sailing.ATTACK_SOURCE_TILES = 2
Sailing.AGGRO_MS = 8000
export type Hostile = { hit: number, sense: number, range: number }
Sailing.HOSTILE = {
	["Hammerhead shark"] = { hit = 7, sense = Sailing.SHARK_TILES, range = Sailing.SHARK_TILES },
	["Tiger shark"] = { hit = 9, sense = Sailing.SHARK_TILES, range = Sailing.SHARK_TILES },
	["Pygmy kraken"] = { hit = 10, sense = Sailing.KRAKEN_SENSE, range = Sailing.KRAKEN_RANGE },
	["Spined kraken"] = { hit = 14, sense = Sailing.KRAKEN_SENSE, range = Sailing.KRAKEN_RANGE },
	["Great white shark"] = { hit = 15, sense = Sailing.SHARK_TILES, range = Sailing.SHARK_TILES },
	["Armoured kraken"] = { hit = 18, sense = Sailing.KRAKEN_SENSE, range = Sailing.KRAKEN_RANGE },
	["Veiled kraken"] = { hit = 19, sense = Sailing.KRAKEN_SENSE, range = Sailing.KRAKEN_RANGE },
	["Vampyre kraken"] = { hit = 22, sense = Sailing.KRAKEN_SENSE, range = Sailing.KRAKEN_RANGE },
} :: { [string]: Hostile }
Sailing.BOAT_VARBIT = 18554
Sailing.KEEL_VARBIT = 19266
Sailing.SLOT_STRIDE = 38
Sailing.KEEL_ARMOUR = { 1, 2, 3, 4, 6, 8, 10 }
Sailing.SHOW_LAYER = "sailing"
Sailing.SHOW_TILES = 48
Sailing.ROUTE_COLOR = Draw.CYAN
Sailing.STEER_COLOR = Draw.MAGENTA
Sailing.HOSTILE_COLOR = Draw.RED
Sailing.HARMLESS_COLOR = Draw.GREEN
Sailing.HAZARD_COLOR = Draw.color(255, 140, 0)
Sailing.POOL_COLOR = Draw.YELLOW
Sailing.LEARNED_COLOR = Draw.color(190, 90, 255)
Sailing.EXPOSED_SLOW = 2
Sailing.HUNTED_SLOW = 4
Sailing.SENSED_SLOW = 6
local function ids(from: number, to: number): { number }
	local list: { number } = {}
	for id = from, to do
		table.insert(list, id)
	end
	return list
end
Sailing.STORM_RESIST_VARBIT = 19248
Sailing.RAPIDS_RESIST_VARBIT = 19249
Sailing.FETID_RESIST_VARBIT = 19252
Sailing.CRYSTAL_RESIST_VARBIT = 19253
Sailing.ICY_RESIST_VARBIT = 19255
Sailing.HAZARDS = {
	{
		name = "stormy seas",
		ids = ids(60426, 60430),
		radius = 12,
		resist = Sailing.STORM_RESIST_VARBIT,
		need = 1,
		upgrade = "an oak mast and linen sails or better",
	},
	{
		name = "fetid waters",
		ids = ids(60356, 60358),
		radius = 4,
		resist = Sailing.FETID_RESIST_VARBIT,
		need = 1,
		upgrade = "an Innoculation station",
	},
	{
		name = "crystal-flecked waters",
		ids = ids(60415, 60423),
		radius = 3,
		resist = Sailing.CRYSTAL_RESIST_VARBIT,
		need = 1,
		upgrade = "an adamant keel or better",
	},
	{
		name = "icy seas",
		ids = ids(60390, 60400),
		radius = 3,
		resist = Sailing.ICY_RESIST_VARBIT,
		need = 1,
		upgrade = "an Eternal brazier",
	},
	{
		name = "gentle rapids",
		ids = { 60352 },
		radius = 2,
		resist = Sailing.RAPIDS_RESIST_VARBIT,
		need = 1,
		upgrade = "an iron helm or better",
	},
	{
		name = "strong rapids",
		ids = { 60353 },
		radius = 2,
		resist = Sailing.RAPIDS_RESIST_VARBIT,
		need = 2,
		upgrade = "a stronger helm",
	},
	{
		name = "powerful rapids",
		ids = { 60354 },
		radius = 2,
		resist = Sailing.RAPIDS_RESIST_VARBIT,
		need = 3,
		upgrade = "a stronger helm",
	},
	{
		name = "deadly rapids",
		ids = { 60355 },
		radius = 2,
		resist = Sailing.RAPIDS_RESIST_VARBIT,
		need = 4,
		upgrade = "a stronger helm",
	},
	{ name = "eternal cold", ids = ids(60401, 60408), radius = 3, need = 1 },
	{ name = "sunbaked seas", ids = ids(60377, 60382), radius = 2, need = 1 },
	{ name = "profane waters", ids = ids(60364, 60370), radius = 4, need = 1 },
	{ name = "cursed seas", ids = ids(60383, 60389), radius = 3, need = 1 },
	{ name = "scalding seas", ids = ids(60409, 60414), radius = 3, need = 1 },
} :: { Hazard }
Sailing.RAPIDS = {
	["Gentle rapids"] = "gentle rapids",
	["Strong rapids"] = "strong rapids",
	["Powerful rapids"] = "powerful rapids",
	["Deadly rapids"] = "deadly rapids",
} :: { [string]: string }
Sailing.FETID_POOLS = ids(60359, 60363)
Sailing.POOL_SLOW = 4
Sailing.HAZARD_MARGIN = 256
Sailing.HAZARD_CHUNK = 512
Sailing.WARNINGS = {
	"not strong enough",
	"No boat can withstand",
	"No hull nor keel",
	"Without an inoculation station",
	"Without a brazier's warmth",
	"sunbaked seas",
}
Sailing.LEARNED_TILES = 6
Sailing.BLOCKER_TILES = 2
Sailing.RETREAT_TILES = 10
Sailing.ESCAPE = "Escape"
Sailing.ESCAPE_ANSWER = "Yes, escape"
Sailing.MAIN_VIEW = 0

local function sidepanel(): any
	return (require :: any)("@volcren/sailing_sidepanel")
end

local function wait(check: () -> boolean, timeout_ms: number?): boolean
	return Widgets.wait_for(check, timeout_ms or Sailing.WAIT_MS, Sailing.POLL_MS)
end

function Sailing.is_aboard(): boolean
	return Host.varbit(Sailing.ABOARD_VARBIT) == 1
end

Sailing.zoom = { min = Camera.BOAT_ZOOM_MIN, max = Camera.ZOOM_MAX }

function Sailing.set_zoom_range(min_percent: number, max_percent: number)
	local span = Camera.ZOOM_MAX - Camera.BOAT_ZOOM_MIN
	Sailing.zoom.min = math.round(Camera.BOAT_ZOOM_MIN + span * math.clamp(min_percent, 0, 100) / 100)
	Sailing.zoom.max = math.round(Camera.BOAT_ZOOM_MIN + span * math.clamp(max_percent, 0, 100) / 100)
end

Sailing.set_zoom_range(Sailing.ZOOM_PERCENT[1], Sailing.ZOOM_PERCENT[2])

function Sailing.apply_zoom(): boolean
	local zoom = Camera.zoom()
	if zoom == nil then
		return false
	end
	if zoom >= Sailing.zoom.min and zoom <= Sailing.zoom.max then
		return true
	end
	local target = math.round(
		Random.mode(math.clamp(zoom, Sailing.zoom.min, Sailing.zoom.max), Sailing.zoom.min, Sailing.zoom.max)
	)
	Log.log("Sailing", `setting the sailing zoom to {target}`)
	return Camera.set_zoom(target)
end

function Sailing.is_navigating(): boolean
	return Host.varbit(Sailing.AT_HELM_VARBIT) == 1
end

function Sailing.mode(): number?
	return (Host.varbit(Sailing.MODE_VARBIT))
end

function Sailing.is_sailing(): boolean
	local mode = Sailing.mode()
	return mode == Sailing.SAILING or mode == Sailing.SLOW
end

function Sailing.is_under_way(): boolean
	return Sailing.is_sailing() or Sailing.mode() == Sailing.REVERSING
end

function Sailing.boat(): Boat?
	if not Sailing.is_aboard() then
		return nil
	end
	return (Host.boat())
end

function Sailing.position(boat: Boat): (number, number)
	return boat.x - boat.local_x // Sailing.TILE + boat.local_x / Sailing.TILE,
		boat.y - boat.local_y // Sailing.TILE + boat.local_y / Sailing.TILE
end

function Sailing.to_sea(boat: Boat, fine_x: number, fine_y: number): (number, number)
	local angle = boat.heading / Sailing.HEADINGS * 2 * math.pi
	local cos, sin = math.cos(angle), math.sin(angle)
	local dx, dy = fine_x - boat.centre_x, fine_y - boat.centre_y
	local x, y = boat.local_x + dx * cos + dy * sin, boat.local_y + dy * cos - dx * sin
	return boat.x - boat.local_x // Sailing.TILE + x / Sailing.TILE,
		boat.y - boat.local_y // Sailing.TILE + y / Sailing.TILE
end

function Sailing.heading_to(dx: number, dy: number): number
	local units = math.atan2(-dx, -dy) / (2 * math.pi) * Sailing.HEADINGS
	return math.round(units) % Sailing.HEADINGS
end

function Sailing.direction(heading: number): number
	return math.round(heading / (Sailing.HEADINGS / Sailing.DIRECTIONS)) % Sailing.DIRECTIONS
end

function Sailing.direction_to(boat: Boat, to: Tile): number
	local x, y = Sailing.position(boat)
	return Sailing.direction(Sailing.heading_to(to.x + 0.5 - x, to.y + 0.5 - y))
end

local function on_deck(name: string): Host.Loc?
	for _, loc in ipairs(Objects.find(name) or {}) do
		if loc.view == nil then
			return loc
		end
	end
	return nil
end

function Sailing.navigate(): boolean
	if Sailing.is_navigating() then
		return true
	end
	if not Sailing.is_aboard() then
		Log.log("Sailing", "not aboard a boat")
		return false
	end
	local helm = on_deck(Sailing.HELM)
	if helm == nil then
		Log.log("Sailing", "the boat's helm isn't found")
		return false
	end
	for _ = 1, Sailing.ATTEMPTS do
		local clicked = Objects.interact(helm, Sailing.NAVIGATE, false, nil, nil, true)
		if Sailing.is_navigating() or clicked and wait(Sailing.is_navigating, Sailing.HELM_MS) then
			return true
		end
	end
	Log.log("Sailing", "couldn't take the helm")
	return false
end

function Sailing.can_trim(): boolean
	return (Host.varbit(Sailing.TRIM_WINDOW_VARBIT) or 0) > 0
end

function Sailing.trim(): boolean
	if not Sailing.can_trim() then
		return false
	end
	local sails = on_deck(Sailing.SAILS)
	if sails == nil then
		Log.log("Sailing", "the boat's sails aren't found")
		return false
	end
	Random.sleep(Sailing.TRIM_REACTION_MS[1], Sailing.TRIM_REACTION_MS[2])
	if not Objects.interact(sails, Sailing.TRIM, false) then
		Log.log("Sailing", "couldn't trim the sails")
		return false
	end
	if
		not wait(function(): boolean
			return not Sailing.can_trim() or (Host.varbit(Sailing.SPEED_BOOST_VARBIT) or 0) > 0
		end)
	then
		Log.log("Sailing", "trimming didn't take")
		return false
	end
	return Sailing.navigate()
end

local function control_button(option: string): Widget?
	local panel = sidepanel()
	for _, button in ipairs(Host.widget_children(panel.GROUP, panel.CONTROLS) or {}) do
		if not button.hidden and button.action == option then
			return button
		end
	end
	return nil
end

function Sailing.can(option: string): boolean
	return control_button(option) ~= nil
end

function Sailing.control(option: string): boolean
	if not Sailing.navigate() then
		return false
	end
	local panel = sidepanel()
	if not panel.open_section("facilities") then
		return false
	end
	local button = panel.control_button(option)
	if button == nil then
		return false
	end
	local before = Sailing.mode()
	local leads_to = Sailing.LEADS_TO[option]
	local id = panel.GROUP * 65536 + panel.CONTROLS
	if
		not Interact.with(button, option, function(entry: Host.MenuEntry): boolean
			return entry.id == id
		end, false)
	then
		if option == Sailing.SET_SAILS and Sailing.can(Sailing.UNSET_SAILS) then
			return true
		end
		Log.log("Sailing", `couldn't press {option}`)
		return false
	end
	if
		wait(function(): boolean
			local mode = Sailing.mode()
			return if leads_to ~= nil then mode == leads_to else mode ~= before
		end)
	then
		return true
	end
	Log.log("Sailing", `{option} didn't change the boat's mode from {before}`)
	return false
end

local function settled(timeout_ms: number): boolean
	local last = Sailing.boat()
	local since = Host.time()
	local still = Host.time()
	while Host.time() - since < timeout_ms do
		Host.sleep(Sailing.POLL_MS * 2)
		local now = Sailing.boat()
		if now == nil or last == nil then
			return false
		end
		if now.local_x ~= last.local_x or now.local_y ~= last.local_y or now.heading ~= last.heading then
			still = Host.time()
		elseif Host.time() - still >= Sailing.POLL_MS * 6 then
			return true
		end
		last = now
	end
	return false
end

function Sailing.stop(): boolean
	if Sailing.is_under_way() then
		local option = if Sailing.can(Sailing.STOP_BOAT) then Sailing.STOP_BOAT else Sailing.UNSET_SAILS
		if not Sailing.control(option) then
			return false
		end
	end
	if settled(Sailing.WAIT_MS * 3) then
		return true
	end
	Log.log("Sailing", "the boat didn't come to rest")
	return false
end

local function project_tile(boat: Boat, tile: Tile): ({ Host.ScreenPoint }?, string?)
	local base_x, base_y = boat.x - boat.local_x // Sailing.TILE, boat.y - boat.local_y // Sailing.TILE
	local x, y = (tile.x - base_x) * Sailing.TILE, (tile.y - base_y) * Sailing.TILE
	return Host.project({
		{ x = x, y = y, z = 0, world_view = 0 },
		{ x = x, y = y + Sailing.TILE, z = 0, world_view = 0 },
		{ x = x + Sailing.TILE, y = y + Sailing.TILE, z = 0, world_view = 0 },
		{ x = x + Sailing.TILE, y = y, z = 0, world_view = 0 },
	})
end

local function sea_quad(boat: Boat, tile: Tile): (Geometry.Quad?, string?, boolean)
	local corners, why = project_tile(boat, tile)
	if corners == nil then
		wait(function(): boolean
			corners, why = project_tile(Sailing.boat() or boat, tile)
			return corners ~= nil
		end)
	end
	if corners == nil then
		return nil, `unprojected: {why or "no error"}`, false
	end
	if #corners < 4 then
		return nil, `projected {#corners} corners`, true
	end
	local points = {}
	for i, p in ipairs(corners) do
		points[i] = Geometry.Point.new(math.round(p.x), math.round(p.y))
	end
	local quad = Geometry.Quad.new(points[1], points[2], points[3], points[4])
	local view, blockers = Toplevel.viewport(), Toplevel.blockers()
	for _, c in ipairs(Geometry.Quad.corners(quad)) do
		if not Toplevel.is_visible(c, view, blockers) then
			return nil, `corner {c.x},{c.y} hidden`, true
		end
	end
	return quad, nil, true
end

local function aim_tile(boat: Boat, direction: number, tiles: number, side: number): Tile
	local x, y = Sailing.position(boat)
	local angle = direction / Sailing.DIRECTIONS * 2 * math.pi
	local ahead_x, ahead_y = -math.sin(angle), -math.cos(angle)
	local reach = tiles + boat.hull.length / Sailing.TILE / 2
	return {
		x = math.floor(x + ahead_x * reach - ahead_y * side),
		y = math.floor(y + ahead_y * reach + ahead_x * side),
	}
end

local function heading_entry(boat: Boat, direction: number): (Host.MenuEntry) -> boolean
	return function(entry: Host.MenuEntry): boolean
		return entry.option == Sailing.SET_HEADING
			and Sailing.direction_to(boat, { x = entry.x, y = entry.y }) == direction
	end
end

local function only_heading(entries: { Host.MenuEntry }): boolean
	for _, entry in ipairs(entries) do
		if entry.option ~= Sailing.SET_HEADING and entry.option ~= Sailing.CANCEL then
			return false
		end
	end
	return true
end

local missed: { string } = {}

local clickable_npcs: { [number]: boolean } = {}

local function clickable(id: number): boolean
	local known = clickable_npcs[id]
	if known == nil then
		local options = Npcs.options(id)
		if options == nil then
			return true
		end
		known = #options > 0
		clickable_npcs[id] = known
	end
	return known
end

local function creature_near(tile: Tile): string?
	for _, npc in ipairs(Host.npcs() or {}) do
		if
			npc.view == 0
			and math.max(math.abs(npc.x - tile.x), math.abs(npc.y - tile.y)) <= Sailing.AIM_CLEAR_TILES
			and clickable(npc.id)
		then
			return npc.name
		end
	end
	return nil
end

local function object_near(tile: Tile): string?
	for _, loc in ipairs(Host.locs() or {}) do
		local dx = math.max(loc.x - tile.x, tile.x - (loc.x + loc.size_x - 1), 0)
		local dy = math.max(loc.y - tile.y, tile.y - (loc.y + loc.size_y - 1), 0)
		if (loc.view or 0) == 0 and loc.clickable and math.max(dx, dy) <= Sailing.AIM_CLEAR_TILES then
			return loc.name or tostring(loc.id)
		end
	end
	return nil
end

local function aim_at(direction: number, tiles: number, side: number): boolean?
	local boat = Sailing.boat()
	if boat == nil then
		return false
	end
	local tile = aim_tile(boat, direction, tiles, side)
	local x, y = Sailing.position(boat)
	local sector = Sailing.HEADINGS / Sailing.DIRECTIONS
	local off = (Sailing.heading_to(tile.x + 0.5 - x, tile.y + 0.5 - y) - direction * sector + Sailing.HEADINGS / 2)
			% Sailing.HEADINGS
		- Sailing.HEADINGS / 2
	if math.abs(off) > sector / 2 * Sailing.AIM_MARGIN then
		return nil
	end
	local quad, hidden, readable = sea_quad(boat, tile)
	if quad == nil then
		table.insert(missed, `{tile.x},{tile.y} {hidden}`)
		return if readable then nil else false
	end
	Mouse.move(quad)
	local entries = Minimenu.entries() or {}
	local fits = heading_entry(Sailing.boat() or boat, direction)
	if not (entries[1] and fits(entries[1])) then
		local top = entries[1]
		table.insert(
			missed,
			if top
				then `{tile.x},{tile.y} showed {Minimenu.text(top)} at {top.x},{top.y}`
				else `{tile.x},{tile.y} showed no menu`
		)
		return nil
	end
	local before = Minimenu.clicked()
	if
		only_heading(entries)
		and tiles > Sailing.AIM_CLEAR_TILES
		and creature_near(tile) == nil
		and object_near(tile) == nil
	then
		Mouse.click()
	elseif not Minimenu.select(Sailing.SET_HEADING, fits) then
		return nil
	end
	local clicked = Minimenu.wait_click(before)
	if clicked and fits(clicked.entry) then
		return true
	end
	Log.log("Sailing", `the heading click picked {clicked and Minimenu.text(clicked.entry) or "nothing"}`)
	return nil
end

local function aim(direction: number): boolean
	local jitter = Random.int(0, Sailing.AIM_JITTER)
	for _, side in ipairs(Sailing.AIM_SIDES) do
		for _, tiles in ipairs(Sailing.AIM_TILES) do
			local result = aim_at(direction, math.max(1, tiles - jitter), side)
			if result ~= nil then
				return result
			end
		end
	end
	return false
end

local function face_heading(direction: number): boolean
	local boat = Sailing.boat()
	if boat == nil then
		return false
	end
	local x, y = Sailing.position(boat)
	local from = { x = math.floor(x), y = math.floor(y) }
	return Camera.look_at(aim_tile(boat, direction, Sailing.AIM_TILES[1], 0), from)
end

function Sailing.set_heading(direction: number): boolean
	if not Sailing.navigate() then
		return false
	end
	missed = {}
	if aim(direction) then
		return true
	end
	if face_heading(direction) and aim(direction) then
		return true
	end
	local zoom = Camera.zoom()
	if zoom and zoom > Sailing.AIM_ZOOM then
		Log.log("Sailing", "zooming out to see the sea ahead")
		if Camera.set_zoom(Sailing.AIM_ZOOM) and aim(direction) then
			return true
		end
	end
	local boat = Sailing.boat()
	local where = if boat then `boat at {boat.x},{boat.y}` else "no boat"
	Log.log(
		"Sailing",
		`no sea tile on screen to set heading {direction}, {where}: {table.concat(missed, "; ", 1, math.min(#missed, 6))}`
	)
	return false
end

function Sailing.armour(): number
	local slot = Host.varbit(Sailing.BOAT_VARBIT) or 0
	if slot < 1 then
		return 0
	end
	local keel = Host.varbit(Sailing.KEEL_VARBIT + (slot - 1) * Sailing.SLOT_STRIDE) or 0
	return Sailing.KEEL_ARMOUR[keel] or 0
end

function Sailing.harms(name: string, armour: number?): boolean
	local hostile = Sailing.HOSTILE[name]
	return hostile ~= nil and hostile.hit > (armour or Sailing.armour())
end

type Seen = {
	danger: Host.Danger,
	avoid: boolean,
	creature: boolean,
	color: Draw.Color,
	label: string,
	sense: number,
	hunted: boolean,
	npc: string?,
}

local function seen(danger: Host.Danger, color: Draw.Color, label: string, avoid: boolean?, creature: boolean?): Seen
	return {
		danger = danger,
		avoid = avoid ~= false,
		creature = creature == true,
		color = color,
		label = label,
		sense = 0,
		hunted = false,
	}
end

local HAZARD_OF: { [number]: Hazard } = {}
local HAZARD_NAMED: { [string]: Hazard } = {}
local POOL: { [number]: boolean } = {}
local MARKER_IDS: { number } = {}
for _, hazard in ipairs(Sailing.HAZARDS) do
	HAZARD_NAMED[hazard.name] = hazard
	for _, id in ipairs(hazard.ids) do
		HAZARD_OF[id] = hazard
		table.insert(MARKER_IDS, id)
	end
end
for _, id in ipairs(Sailing.FETID_POOLS) do
	POOL[id] = true
	table.insert(MARKER_IDS, id)
end

type Marker = { id: number, x: number, y: number, half: number }
type Mark = { hazard: Hazard, danger: Host.Danger }
type Shown = { legs: { Tile }, next: number, seen: { Seen }, steer: Point? }

local charted: { [number]: { Marker } } = {}
local learned: { Host.Danger } = {}
local shown: Shown? = nil
local planned: { [string]: boolean } = {}
local planned_at = 0
local avoiding: (() -> { Host.Danger })? = nil
local hunted: { [string]: number } = {}
local hunted_since = 0

local function circle(danger: Host.Danger, color: Draw.Color)
	local sides = 16
	local cx, cy = danger.x + 0.5, danger.y + 0.5
	for i = 1, sides do
		local a, b = (i - 1) / sides * 2 * math.pi, i / sides * 2 * math.pi
		DebugDraw.line(
			{ x = cx + math.cos(a) * danger.radius, y = cy + math.sin(a) * danger.radius },
			{ x = cx + math.cos(b) * danger.radius, y = cy + math.sin(b) * danger.radius },
			color,
			2
		)
	end
end

local function paint()
	local now = shown
	local boat = Sailing.boat()
	if now == nil or boat == nil then
		return
	end
	local x, y = Sailing.position(boat)
	local from = { x = x, y = y }
	for i = now.next, #now.legs do
		local leg = now.legs[i]
		local to = { x = leg.x + 0.5, y = leg.y + 0.5 }
		DebugDraw.line(from, to, Sailing.ROUTE_COLOR, 2)
		from = to
	end
	local goal = now.legs[#now.legs]
	if goal then
		DebugDraw.outline({ goal }, Sailing.ROUTE_COLOR, 3)
	end
	if now.steer then
		DebugDraw.line({ x = x, y = y }, now.steer, Sailing.STEER_COLOR, 3)
	end
	for _, item in ipairs(now.seen) do
		local d = item.danger
		if math.max(math.abs(d.x - x), math.abs(d.y - y)) - d.radius <= Sailing.SHOW_TILES then
			if item.avoid then
				circle(d, item.color)
			end
			if item.creature then
				DebugDraw.label({ x = d.x + 0.5, y = d.y + 0.5 }, item.label, item.color, true)
			end
		end
	end
end

local function show(legs: { Tile }?, sights: { Seen })
	if not DebugDraw.on() then
		return
	end
	shown = { legs = legs or {}, next = 1, seen = sights, steer = nil }
	DebugDraw.set(Sailing.SHOW_LAYER, paint)
end

local function steer(target: Point)
	local now = shown
	if now and DebugDraw.on() then
		now.steer = target
		DebugDraw.render()
	end
end

local function passed(segment: number)
	local now = shown
	if now and now.next ~= segment and DebugDraw.on() then
		now.next = segment
		DebugDraw.render()
	end
end

local function hide()
	if shown then
		shown = nil
		DebugDraw.set(Sailing.SHOW_LAYER, nil)
	end
end

local function markers(area: Host.Corners): { Marker }
	local found: { Marker } = {}
	local chunk = Sailing.HAZARD_CHUNK
	for cx = area.x1 // chunk, area.x2 // chunk do
		for cy = area.y1 // chunk, area.y2 // chunk do
			local key = cx * 4096 + cy
			local list = charted[key]
			if list == nil then
				local scanned: { Marker } = {}
				local corners =
					{ x1 = cx * chunk, y1 = cy * chunk, x2 = cx * chunk + chunk - 1, y2 = cy * chunk + chunk - 1 }
				for _, loc in ipairs(Host.cache_locs(corners, { plane = 0, ids = MARKER_IDS }) or {}) do
					local half = math.max(loc.size_x, loc.size_y) // 2
					table.insert(scanned, { id = loc.id, x = loc.x + half, y = loc.y + half, half = half })
				end
				charted[key] = scanned
				list = scanned
			end
			for _, marker in ipairs(list) do
				if marker.x >= area.x1 and marker.x <= area.x2 and marker.y >= area.y1 and marker.y <= area.y2 then
					table.insert(found, marker)
				end
			end
		end
	end
	return found
end

function Sailing.protected(hazard: Hazard): boolean
	return hazard.resist ~= nil and (Host.varbit(hazard.resist) or 0) >= hazard.need
end

local function reach(hazard: Hazard, half: number): number
	return hazard.radius + math.ceil(half * math.sqrt(2))
end

local function marks(area: Host.Corners): ({ Mark }, { Host.Danger }, { Seen })
	local blocked: { Mark } = {}
	local slow: { Host.Danger } = {}
	local sights: { Seen } = {}
	local exposed: { [Hazard]: boolean } = {}
	for _, hazard in ipairs(Sailing.HAZARDS) do
		exposed[hazard] = not Sailing.protected(hazard)
	end
	for _, marker in ipairs(markers(area)) do
		local hazard = HAZARD_OF[marker.id]
		if POOL[marker.id] then
			local pool: Host.Danger = {
				x = marker.x,
				y = marker.y,
				radius = math.ceil(marker.half * math.sqrt(2)),
				slow = Sailing.POOL_SLOW,
			}
			table.insert(slow, pool)
			table.insert(sights, seen(pool, Sailing.POOL_COLOR, "fetid pool\n(slow)"))
		elseif hazard and exposed[hazard] then
			local danger: Host.Danger = { x = marker.x, y = marker.y, radius = reach(hazard, marker.half) }
			table.insert(blocked, { hazard = hazard, danger = danger })
			table.insert(sights, seen(danger, Sailing.HAZARD_COLOR, hazard.name))
		end
	end
	return blocked, slow, sights
end

local function attackers(npcs: { Host.Npc })
	local me = Host.game_state().position
	if me == nil then
		return
	end
	local now = Host.time()
	for _, shot in ipairs(Host.projectiles() or {}) do
		local at_us = math.max(math.abs(shot.target_x - me.x), math.abs(shot.target_y - me.y))
			<= Sailing.ATTACK_TARGET_TILES
		if at_us then
			for _, npc in ipairs(npcs) do
				local from = math.max(math.abs(npc.x - shot.source_x), math.abs(npc.y - shot.source_y))
				if Sailing.HOSTILE[npc.name] and from <= Sailing.ATTACK_SOURCE_TILES then
					if (hunted[npc.name] or 0) < now then
						hunted_since = now
						Log.log("Sailing", `attacked by a {npc.name}; keeping clear of their attack range`)
					end
					hunted[npc.name] = now + Sailing.AGGRO_MS
				end
			end
		end
	end
end

local function sighted(): { Seen }
	local sights: { Seen } = {}
	local armour = Sailing.armour()
	local npcs = Host.npcs() or {}
	attackers(npcs)
	local now = Host.time()
	for _, npc in ipairs(npcs) do
		local hostile = Sailing.HOSTILE[npc.name]
		if hostile then
			local hit = hostile.hit
			local danger: Host.Danger = { x = npc.x, y = npc.y, radius = hostile.range }
			if hit > armour then
				local sight = seen(danger, Sailing.HOSTILE_COLOR, `{npc.name}\nhits up to {hit - armour}`, true, true)
				sight.sense = hostile.sense
				sight.hunted = (hunted[npc.name] or 0) >= now
				sight.npc = `{npc.view}:{npc.index}`
				table.insert(sights, sight)
			else
				table.insert(sights, seen(danger, Sailing.HARMLESS_COLOR, `{npc.name}\nharmless`, false, true))
			end
		end
	end
	for _, loc in ipairs(Host.locs() or {}) do
		local rapids = if loc.name then Sailing.RAPIDS[loc.name] else nil
		local hazard = if rapids then HAZARD_NAMED[rapids] else nil
		if loc.view == Sailing.MAIN_VIEW and hazard and not Sailing.protected(hazard) then
			local half = math.max(loc.size_x, loc.size_y) // 2
			local danger: Host.Danger = { x = loc.x + half, y = loc.y + half, radius = reach(hazard, half) }
			table.insert(sights, seen(danger, Sailing.HAZARD_COLOR, rapids :: string))
		end
	end
	return sights
end

local function avoided(sights: { Seen }): { Host.Danger }
	local dangers: { Host.Danger } = {}
	for _, item in ipairs(sights) do
		if item.avoid and not item.creature then
			table.insert(dangers, item.danger)
		end
	end
	return dangers
end

local function creatures(sights: { Seen }): { Host.Danger }
	local found: { Host.Danger } = {}
	for _, item in ipairs(sights) do
		if item.avoid and item.creature then
			table.insert(found, item.danger)
		end
	end
	return found
end

local function weighted(sights: { Seen }): { Host.Danger }
	local costs: { Host.Danger } = {}
	for _, item in ipairs(sights) do
		if item.avoid and item.creature then
			local danger = item.danger
			table.insert(costs, {
				x = danger.x,
				y = danger.y,
				radius = danger.radius,
				slow = if item.hunted then Sailing.HUNTED_SLOW else Sailing.EXPOSED_SLOW,
			})
			table.insert(costs, { x = danger.x, y = danger.y, radius = item.sense, slow = Sailing.SENSED_SLOW })
		end
	end
	return costs
end

local function around(from: Tile, to: Tile): Host.Corners
	local margin = Sailing.HAZARD_MARGIN
	return {
		x1 = math.min(from.x, to.x) - margin,
		y1 = math.min(from.y, to.y) - margin,
		x2 = math.max(from.x, to.x) + margin,
		y2 = math.max(from.y, to.y) + margin,
	}
end

function Sailing.dangers(to: Tile): { Host.Danger }
	local sights = sighted()
	local dangers = avoided(sights)
	local rings = weighted(sights)
	table.move(rings, 1, #rings, #dangers + 1, dangers)
	local boat = Sailing.boat()
	if boat == nil then
		return dangers
	end
	local x, y = Sailing.position(boat)
	local blocked, slow = marks(around({ x = math.floor(x), y = math.floor(y) }, to))
	for _, mark in ipairs(blocked) do
		table.insert(dangers, mark.danger)
	end
	table.move(slow, 1, #slow, #dangers + 1, dangers)
	table.move(learned, 1, #learned, #dangers + 1, dangers)
	return dangers
end

function Sailing.escape(): boolean
	for _, helm in ipairs(Objects.find(Sailing.HELM) or {}) do
		if helm.view ~= Sailing.MAIN_VIEW then
			return Objects.interact(helm, Sailing.ESCAPE, false, nil, nil, true)
				and wait(function(): boolean
					if not Sailing.is_aboard() then
						return true
					end
					if ChatOptions.contains(Sailing.ESCAPE_ANSWER) then
						ChatOptions.select(Sailing.ESCAPE_ANSWER)
					elseif ChatOptions.contains_continue() then
						ChatOptions.continue_chat()
					end
					return false
				end, Sailing.LEAVE_MS)
		end
	end
	Log.log("Sailing", "no helm to escape from")
	return false
end

type Point = { x: number, y: number }

local function segment_gap(px: number, py: number, a: Point, b: Point): number
	local dx, dy = b.x - a.x, b.y - a.y
	local length = dx * dx + dy * dy
	local t = if length == 0 then 0 else math.clamp(((px - a.x) * dx + (py - a.y) * dy) / length, 0, 1)
	return math.sqrt((a.x + dx * t - px) ^ 2 + (a.y + dy * t - py) ^ 2)
end

local function crossed(from: Tile, legs: { Tile }, blocked: { Mark }): string
	local names: { string } = {}
	local seen: { [Hazard]: boolean } = {}
	for _, mark in ipairs(blocked) do
		local d = mark.danger
		local at: Point = from
		for _, leg in ipairs(legs) do
			if not seen[mark.hazard] and segment_gap(d.x, d.y, at, leg) < d.radius then
				seen[mark.hazard] = true
				local upgrade = mark.hazard.upgrade
				table.insert(names, if upgrade then `{mark.hazard.name} (needs {upgrade})` else mark.hazard.name)
			end
			at = leg
		end
	end
	return if #names == 0
		then "no route around the hazards"
		else `the only way crosses {table.concat(names, ", ")}, which the boat can't cross`
end

local function plan(to: Tile): ({ Tile }?, string?, boolean)
	local boat = Sailing.boat()
	if boat == nil then
		return nil, "not aboard a boat", false
	end
	local x, y = Sailing.position(boat)
	local from = { x = math.floor(x), y = math.floor(y) }
	local blocked, slow, charted_sights = marks(around(from, to))
	local sights = sighted()
	local dangers = avoided(sights)
	local seen_creatures = creatures(sights)
	local rings = weighted(sights)
	table.move(rings, 1, #rings, #dangers + 1, dangers)
	table.move(charted_sights, 1, #charted_sights, #sights + 1, sights)
	for _, danger in ipairs(learned) do
		table.insert(sights, seen(danger, Sailing.LEARNED_COLOR, "warned here"))
	end
	local open = table.clone(dangers)
	table.move(slow, 1, #slow, #open + 1, open)
	for _, mark in ipairs(blocked) do
		table.insert(dangers, mark.danger)
	end
	table.move(slow, 1, #slow, #dangers + 1, dangers)
	table.move(learned, 1, #learned, #dangers + 1, dangers)
	if avoiding then
		local extra = avoiding()
		table.move(extra, 1, #extra, #dangers + 1, dangers)
		table.move(extra, 1, #extra, #open + 1, open)
	end
	local legs, why = Host.sea_route(from, to, boat.hull, dangers)
	planned = {}
	for _, item in ipairs(sights) do
		if item.npc and item.avoid then
			planned[item.npc] = true
		end
	end
	planned_at = Host.time()
	if DebugDraw.on() then
		local ends = if legs and #legs > 0 then `{legs[#legs].x},{legs[#legs].y}` else "nowhere"
		local first: { string } = {}
		for i = 1, math.min(4, if legs then #legs else 0) do
			local leg = (legs :: { Tile })[i]
			table.insert(first, `{leg.x},{leg.y}`)
		end
		local reason = if why then ": " .. why else ""
		Log.log(
			"Sailing",
			`planned {legs and #legs or 0} legs from {from.x},{from.y} to {ends} weighing {#seen_creatures} creatures via {table.concat(
				first,
				" "
			)}{reason}`
		)
	end
	show(legs, sights)
	if legs or #blocked + #learned == 0 then
		return legs, why, false
	end
	local through = Host.sea_route(from, to, boat.hull, open)
	if through == nil then
		return nil, why, false
	end
	return nil, crossed(from, through, blocked), true
end

function Sailing.route(to: Tile): ({ Tile }?, string?)
	local legs, why = plan(to)
	return legs, why
end

local function distance(boat: Boat, to: Tile): number
	local x, y = Sailing.position(boat)
	return math.sqrt((to.x + 0.5 - x) ^ 2 + (to.y + 0.5 - y) ^ 2)
end

local sea: { [number]: boolean } = {}

local function open_sea(x: number, y: number): boolean
	local key = x * 65536 + y
	local known = sea[key]
	if known == nil then
		known = (Host.sea_room({ x = x, y = y }) or 0) > 0
		sea[key] = known
	end
	return known
end

local function forward(direction: number): (number, number)
	local angle = direction / Sailing.DIRECTIONS * 2 * math.pi
	return -math.sin(angle), -math.cos(angle)
end

local function hull_fits(hull: Host.Hull, x: number, y: number, direction: number): boolean
	local ahead_x, ahead_y = forward(direction)
	local ahead, side = -hull.y / Sailing.TILE, hull.x / Sailing.TILE
	local length = hull.length / Sailing.TILE - Sailing.HULL_SLACK * 2
	local width = hull.width / Sailing.TILE - Sailing.HULL_SLACK * 2
	local rows, columns = math.ceil(length / Sailing.HULL_STEP), math.ceil(width / Sailing.HULL_STEP)
	for row = 0, rows do
		local along_hull = ahead - length / 2 + length * row / rows
		for column = 0, columns do
			local across = side - width / 2 + width * column / columns
			if
				not open_sea(
					math.floor(x + ahead_x * along_hull - ahead_y * across),
					math.floor(y + ahead_y * along_hull + ahead_x * across)
				)
			then
				return false
			end
		end
	end
	return true
end

local function turn_fits(hull: Host.Hull, x: number, y: number, from: number, to: number, stride: number): boolean
	local steps = (to - from) % Sailing.DIRECTIONS
	local turn = 1
	if steps > Sailing.DIRECTIONS / 2 then
		steps, turn = Sailing.DIRECTIONS - steps, -1
	end
	for step = 1, steps do
		local direction = (from + step * turn) % Sailing.DIRECTIONS
		local ahead_x, ahead_y = forward(direction)
		x += ahead_x * stride
		y += ahead_y * stride
		if not hull_fits(hull, x, y, direction) then
			return false
		end
	end
	return true
end

local function way_back(boat: Boat, want: number?, failed: { [number]: boolean }): number?
	local x, y = Sailing.position(boat)
	local from = Sailing.direction(boat.heading)
	local best: number?, best_clears, best_score = nil, false, -math.huge
	for turn = -Sailing.DIRECTIONS / 2 + 1, Sailing.DIRECTIONS / 2 do
		local direction = (from + turn) % Sailing.DIRECTIONS
		if not failed[direction] and turn_fits(boat.hull, x, y, from, direction, 0) then
			local ahead_x, ahead_y = forward(direction)
			local tiles, clears = 0, false
			while tiles < Sailing.BACK_TILES do
				if want and turn_fits(boat.hull, x - ahead_x * tiles, y - ahead_y * tiles, direction, want, 0) then
					clears = true
					break
				end
				local further = tiles + Sailing.HULL_STEP
				if not hull_fits(boat.hull, x - ahead_x * further, y - ahead_y * further, direction) then
					break
				end
				tiles = further
			end
			local score = (if clears then -tiles else tiles) - math.abs(turn) / 4
			if clears and not best_clears or clears == best_clears and score > best_score then
				best, best_clears, best_score = direction, clears, score
			end
		end
	end
	return best
end

local function run_back(enough: (boat: Boat, elapsed_ms: number) -> boolean): boolean
	local boat = Sailing.boat()
	if boat == nil or not Sailing.control(Sailing.REVERSE) then
		return false
	end
	local from_x, from_y = Sailing.position(boat)
	local since = Host.time()
	local last_x, last_y, moved_at = from_x, from_y, since
	local reached = false
	wait(function(): boolean
		local now = Sailing.boat()
		if now == nil then
			return true
		end
		local x, y = Sailing.position(now)
		if x ~= last_x or y ~= last_y then
			last_x, last_y, moved_at = x, y, Host.time()
		end
		reached = enough(now, Host.time() - since)
		return reached or Host.time() - moved_at >= Sailing.BLOCKED_MS
	end, Sailing.LEAVE_MS)
	Sailing.stop()
	return reached or math.sqrt((last_x - from_x) ^ 2 + (last_y - from_y) ^ 2) >= Sailing.STUCK_TILES
end

local function halt_in_place()
	if Sailing.mode() ~= Sailing.STOPPED then
		run_back(function(): boolean
			return true
		end)
	end
end

local function turn_in_place(direction: number): boolean
	halt_in_place()
	return Sailing.set_heading(direction)
		and wait(function(): boolean
			local boat = Sailing.boat()
			return boat ~= nil and Sailing.direction(boat.heading) == direction
		end, Sailing.TICK_MS * Sailing.DIRECTIONS)
end

local function back_out(want: number?, enough: (boat: Boat, elapsed_ms: number) -> boolean): boolean
	local failed: { [number]: boolean } = {}
	for _ = 0, Sailing.ATTEMPTS do
		local boat = Sailing.boat()
		local direction = boat and way_back(boat, want, failed)
		if boat == nil or direction == nil then
			return false
		end
		if (direction == Sailing.direction(boat.heading) or turn_in_place(direction)) and run_back(enough) then
			return true
		end
		failed[direction] = true
	end
	return false
end

local function first_direction(boat: Boat, legs: { Tile }): number
	local x, y = Sailing.position(boat)
	local dx, dy = 0, 0
	for _, leg in ipairs(legs) do
		dx, dy = leg.x + 0.5 - x, leg.y + 0.5 - y
		if math.sqrt(dx * dx + dy * dy) >= Sailing.CLEAR_LEG_TILES then
			break
		end
	end
	return Sailing.direction(Sailing.heading_to(dx, dy))
end

local function make_way(to: Tile, legs: { Tile }): ({ Tile }?, string?, boolean)
	local route: { Tile }?, why: string?, hazards = legs, nil, false
	for _ = 0, Sailing.ATTEMPTS do
		local boat = Sailing.boat()
		if boat == nil or route == nil or #route == 0 then
			break
		end
		local x, y = Sailing.position(boat)
		local from, want = Sailing.direction(boat.heading), first_direction(boat, route)
		if turn_fits(boat.hull, x, y, from, want, 0) then
			local stride = Sailing.FULL_SPEED * Sailing.TICK_MS / 1000
			if not turn_fits(boat.hull, x, y, from, want, stride) then
				halt_in_place()
			end
			break
		end
		Log.log("Sailing", `no room to turn from {from} to {want}; backing out first`)
		local moved = back_out(want, function(now: Boat): boolean
			local now_x, now_y = Sailing.position(now)
			return turn_fits(now.hull, now_x, now_y, Sailing.direction(now.heading), want, 0)
		end)
		route, why, hazards = plan(to)
		if not moved then
			break
		end
	end
	return route, why, hazards
end

local function leave_berth(to: Tile): boolean
	Log.log("Sailing", "reversing out to open sea")
	return back_out(nil, function(): boolean
		return Sailing.route(to) ~= nil
	end)
end

local function back_off(blocked: boolean): boolean
	local boat = Sailing.boat()
	if not blocked then
		Log.log("Sailing", "the boat hasn't turned from where it lay; reversing out")
	elseif boat then
		local ahead = aim_tile(boat, Sailing.direction(boat.heading), 1, 0)
		table.insert(learned, { x = ahead.x, y = ahead.y, radius = Sailing.BLOCKER_TILES })
		Log.log("Sailing", `the boat is stuck; backing off and steering clear of {ahead.x},{ahead.y}`)
	else
		Log.log("Sailing", "the boat is stuck; backing off")
	end
	if not Sailing.stop() then
		return false
	end
	local reverse_ms = Random.int(Sailing.REVERSE_MS, Sailing.REVERSE_MS * 3 // 2)
	back_out(nil, function(_, elapsed_ms: number): boolean
		return elapsed_ms >= reverse_ms
	end)
	return Sailing.stop()
end

local function lay_still(x: number, y: number): boolean
	local boat = Sailing.boat()
	if boat == nil then
		return false
	end
	local bx, by = Sailing.position(boat)
	return math.sqrt((bx - x) ^ 2 + (by - y) ^ 2) < Sailing.BERTH_TILES
end

local function pursue(line: { Point }, x: number, y: number, from: number): (number, Point)
	local best, segment, along = math.huge, from, 0
	for i = from, math.min(from + Sailing.SEGMENTS_AHEAD, #line - 1) do
		local a, b = line[i], line[i + 1]
		local dx, dy = b.x - a.x, b.y - a.y
		local length = dx * dx + dy * dy
		local t = if length == 0 then 1 else math.clamp(((x - a.x) * dx + (y - a.y) * dy) / length, 0, 1)
		local gap = (x - a.x - dx * t) ^ 2 + (y - a.y - dy * t) ^ 2
		if gap <= best then
			best, segment, along = gap, i, t
		end
	end
	local left = Sailing.LOOKAHEAD
	local i, t = segment, along
	while true do
		local a, b = line[i], line[i + 1]
		local length = math.sqrt((b.x - a.x) ^ 2 + (b.y - a.y) ^ 2)
		local rest = length * (1 - t)
		if rest >= left or i + 1 >= #line then
			local f = if length == 0 then 1 else math.min(1, t + left / length)
			return segment, { x = a.x + (b.x - a.x) * f, y = a.y + (b.y - a.y) * f }
		end
		left -= rest
		i, t = i + 1, 0
	end
end

local function blocks(
	line: { Point },
	segment: number,
	x: number,
	y: number,
	danger: Host.Danger,
	radius: number
): boolean
	local goal = line[#line]
	local cx, cy = danger.x + 0.5, danger.y + 0.5
	local clear = radius + 1
	if math.sqrt((cx - x) ^ 2 + (cy - y) ^ 2) <= clear or math.sqrt((cx - goal.x) ^ 2 + (cy - goal.y) ^ 2) <= clear then
		return false
	end
	local from: Point = { x = x, y = y }
	for i = segment + 1, #line do
		if segment_gap(cx, cy, from, line[i]) < radius then
			return true
		end
		from = line[i]
	end
	return false
end

local function danger_ahead(line: { Point }, segment: number, x: number, y: number): boolean
	local sights = sighted()
	if hunted_since > planned_at then
		return true
	end
	for _, danger in ipairs(avoided(sights)) do
		if blocks(line, segment, x, y, danger, danger.radius) then
			return true
		end
	end
	local avoid = avoiding
	for _, danger in ipairs(if avoid then avoid() else {}) do
		if danger.slow == nil and blocks(line, segment, x, y, danger, danger.radius) then
			return true
		end
	end
	for _, item in ipairs(sights) do
		local danger = item.danger
		if item.avoid and item.npc and not planned[item.npc] and blocks(line, segment, x, y, danger, danger.radius) then
			return true
		end
	end
	return false
end

local function warned(since: number): string?
	for _, message in ipairs(Chat.new_messages(since) or {}) do
		for _, warning in ipairs(Sailing.WARNINGS) do
			if string.find(message.text, warning, 1, true) then
				return message.text
			end
		end
	end
	return nil
end

local function last_uid(): number
	local last = Chat.last_message()
	return if last then last.uid else 0
end

type Track = { Point }
type Outcome = "arrived" | "stuck" | "danger" | "hazard" | "overshot" | "failed"

local function among_creatures(): boolean
	local boat = Sailing.boat()
	if boat == nil then
		return false
	end
	local x, y = Sailing.position(boat)
	for _, item in ipairs(sighted()) do
		local danger = item.danger
		if
			item.npc
			and planned[item.npc]
			and math.sqrt((danger.x + 0.5 - x) ^ 2 + (danger.y + 0.5 - y) ^ 2) <= danger.radius
		then
			return true
		end
	end
	return false
end

local function along(px: number, py: number, a: Point, b: Point): number
	local dx, dy = b.x - a.x, b.y - a.y
	local length = dx * dx + dy * dy
	return if length == 0 then 1 else math.clamp(((px - a.x) * dx + (py - a.y) * dy) / length, 0, 1)
end

local function past_end(px: number, py: number, a: Point, b: Point): number
	local length = math.sqrt((b.x - a.x) ^ 2 + (b.y - a.y) ^ 2)
	if length == 0 then
		return 0
	end
	return ((px - b.x) * (b.x - a.x) + (py - b.y) * (b.y - a.y)) / length
end

local function leg_direction(a: Point, b: Point): number
	return Sailing.direction(Sailing.heading_to(b.x - a.x, b.y - a.y))
end

local function turn_lead(from: number, to: number, speed: number): number
	local steps = math.abs(from - to) % Sailing.DIRECTIONS
	steps = math.min(steps, Sailing.DIRECTIONS - steps)
	local rate = 2 * math.pi / Sailing.DIRECTIONS / (Sailing.TICK_MS / 1000)
	local lead = speed / rate * math.tan(steps * math.pi / Sailing.DIRECTIONS / 2) + speed * Sailing.REACTION_MS / 1000
	return math.min(lead, Sailing.MAX_LEAD_TILES)
end

local function leg_length(a: Point, b: Point): number
	return math.sqrt((b.x - a.x) ^ 2 + (b.y - a.y) ^ 2)
end

local function back_to(x: number, y: number, a: Point, b: Point, leg: number, steps: number): number
	local t = along(x, y, a, b)
	local to_x, to_y = a.x + (b.x - a.x) * t - x, a.y + (b.y - a.y) * t - y
	for _, direction in ipairs({ (leg + steps) % Sailing.DIRECTIONS, (leg - steps) % Sailing.DIRECTIONS }) do
		local angle = direction / Sailing.DIRECTIONS * 2 * math.pi
		if -math.sin(angle) * to_x - math.cos(angle) * to_y > 0 then
			return direction
		end
	end
	return leg
end

local function inside(boat: Boat, area: Host.Corners?): boolean
	if area == nil then
		return false
	end
	local x, y = Sailing.position(boat)
	local tx, ty = math.floor(x), math.floor(y)
	return tx >= area.x1 and tx <= area.x2 and ty >= area.y1 and ty <= area.y2
end

local function follow(
	legs: { Tile },
	arrive: number,
	within: Host.Corners?,
	deadline: number,
	underway: (() -> ())?,
	track: Track,
	halt: boolean,
	done: ((boat: Boat) -> boolean)?
): Outcome
	local goal = legs[#legs]
	local aimed: number? = nil
	local boat = Sailing.boat()
	if boat == nil then
		return "failed"
	end
	local mark_x, mark_y = Sailing.position(boat)
	local line: { Point } = { { x = mark_x, y = mark_y } }
	for _, leg in ipairs(legs) do
		table.insert(line, { x = leg.x + 0.5, y = leg.y + 0.5 })
	end
	local segment = 1
	local since = last_uid()
	local marked = Host.time()
	local turned = Host.time()
	local last_heading = boat.heading
	local face_at = Host.time()
	local drift = Random.int(Sailing.DRIFT_TILES[1], Sailing.DRIFT_TILES[2])
	local correcting = false
	local speeds = { [Sailing.SAILING] = Sailing.FULL_SPEED, [Sailing.SLOW] = Sailing.SLOW_SPEED }
	local seen_x, seen_y, seen_at = mark_x, mark_y, Host.time()
	while Host.time() < deadline do
		boat = Sailing.boat()
		if boat == nil then
			return "failed"
		end
		local coast = (speeds[Sailing.mode() :: number] or 0) * Sailing.COAST_S
		local angle = boat.heading / Sailing.HEADINGS * 2 * math.pi
		local rest = table.clone(boat)
		rest.x += -math.sin(angle) * coast
		rest.y += -math.cos(angle) * coast
		if distance(rest, goal) <= arrive or inside(rest, within) or done ~= nil and done(rest) then
			return if not halt or Sailing.stop() then "arrived" else "failed"
		end
		local x, y = Sailing.position(boat)
		local mode = Sailing.mode()
		local moving = mode == Sailing.SAILING or mode == Sailing.SLOW
		local elapsed = (Host.time() - seen_at) / 1000
		if moving and elapsed > 0 and boat.heading == last_heading then
			local measured = leg_length({ x = seen_x, y = seen_y }, { x = x, y = y }) / elapsed
			speeds[mode :: number] = math.max(speeds[mode :: number] * 0.8, measured)
		end
		seen_x, seen_y, seen_at = x, y, Host.time()
		local speed = if moving then speeds[mode :: number] else 0
		local last = track[#track]
		if last == nil or math.sqrt((x - last.x) ^ 2 + (y - last.y) ^ 2) >= 1 then
			table.insert(track, { x = x, y = y })
		end
		local warning = warned(since)
		if warning then
			Log.log("Sailing", `ran into a hazard: {Chat.clean(warning)}`)
			return "hazard"
		end
		local target: Point
		segment, target = pursue(line, x, y, segment)
		passed(segment)
		if segment == #line - 1 and past_end(x, y, line[segment], line[segment + 1]) > Sailing.OVERSHOOT_TILES then
			return "overshot"
		end
		if Host.time() >= face_at then
			Camera.face(
				{ x = math.floor(target.x), y = math.floor(target.y) },
				true,
				{ x = math.floor(x), y = math.floor(y) }
			)
			face_at = Host.time() + Random.int(Sailing.FACE_MS[1], Sailing.FACE_MS[2])
		end
		if danger_ahead(line, segment, x, y) then
			return "danger"
		end
		local a, b = line[segment], line[segment + 1] or line[segment]
		local leg = leg_direction(a, b)
		local corner = math.sqrt((b.x - x) ^ 2 + (b.y - y) ^ 2)
		local want = leg
		local after = line[segment + 2]
		local next_leg = if after then leg_direction(b, after) else leg
		local room_after = if after then leg_length(b, after) else math.huge
		local tight = turn_lead(leg, next_leg, speeds[Sailing.SAILING]) > room_after
		local pivot = turn_lead(leg, next_leg, speeds[Sailing.SLOW]) > room_after
		local brake = turn_lead(leg, next_leg, speeds[Sailing.SAILING]) + Sailing.BRAKE_TILES
		local slow = distance(boat, goal) <= Sailing.SLOW_GOAL_TILES or tight and corner <= brake
		if mode == Sailing.SAILING and slow then
			Sailing.control(Sailing.LOWER_SPEED)
		elseif mode == Sailing.SLOW and not slow then
			Sailing.control(Sailing.RAISE_SPEED)
		end
		if after and pivot and corner <= speeds[Sailing.SAILING] * Sailing.REACTION_MS / 1000 + 1 then
			want = next_leg
			correcting = false
			if moving and Sailing.direction(boat.heading) ~= next_leg then
				Log.log("Sailing", `stopping to turn in place onto a {math.floor(room_after)}-tile leg`)
				if not Sailing.control(Sailing.UNSET_SAILS) then
					return "failed"
				end
				turned = Host.time()
			end
		elseif after and corner <= turn_lead(leg, next_leg, speed) then
			want = next_leg
			correcting = false
		else
			local gap = segment_gap(x, y, a, b)
			local room = (Host.sea_room({ x = math.floor(x), y = math.floor(y) }) or 0)
				- boat.hull.width / Sailing.TILE / 2
				- 1
			if gap <= Sailing.REJOIN_TILES then
				if correcting then
					drift = Random.int(Sailing.DRIFT_TILES[1], Sailing.DRIFT_TILES[2])
				end
				correcting = false
			elseif gap > math.min(drift, room) then
				correcting = true
			end
			if correcting then
				want = back_to(x, y, a, b, leg, if gap > Sailing.LOOKAHEAD then 2 else 1)
			end
		end
		if want ~= aimed then
			steer(target)
			if not Sailing.set_heading(want) then
				return "failed"
			end
			aimed = want
			turned = Host.time()
		elseif not Sailing.is_sailing() then
			if Sailing.direction(boat.heading) == aimed then
				if not Sailing.control(Sailing.SET_SAILS) then
					return "failed"
				end
				marked = Host.time()
			elseif boat.heading ~= last_heading then
				turned = Host.time()
			elseif Host.time() - turned >= Sailing.STUCK_MS then
				return "stuck"
			end
		elseif
			Sailing.direction(boat.heading) ~= aimed
			and boat.heading == last_heading
			and Host.time() - turned >= Sailing.STUCK_MS
		then
			Log.log(
				"Sailing",
				`the boat holds direction {Sailing.direction(boat.heading)} instead of {aimed}; steering again`
			)
			aimed = nil
		end
		last_heading = boat.heading
		if Sailing.is_sailing() and Sailing.can_trim() then
			Sailing.trim()
		end
		if math.sqrt((x - mark_x) ^ 2 + (y - mark_y) ^ 2) >= Sailing.STUCK_TILES then
			mark_x, mark_y, marked = x, y, Host.time()
		elseif Sailing.is_sailing() and Host.time() - marked >= Sailing.STUCK_MS then
			return "stuck"
		end
		if underway then
			underway()
		end
		Random.sleep(Sailing.POLL_MS * 3, Sailing.POLL_MS * 5)
	end
	return "failed"
end

local function retreat(track: Track, deadline: number): boolean
	local here = track[#track]
	if here == nil then
		return Sailing.stop()
	end
	table.insert(learned, { x = math.floor(here.x), y = math.floor(here.y), radius = Sailing.LEARNED_TILES })
	for i = #track, 1, -1 do
		local back = track[i]
		if math.sqrt((back.x - here.x) ^ 2 + (back.y - here.y) ^ 2) >= Sailing.RETREAT_TILES or i == 1 then
			Log.log("Sailing", "turning back out of the hazard")
			local result = follow(
				{ { x = math.floor(back.x), y = math.floor(back.y) } },
				1,
				nil,
				deadline,
				nil,
				{},
				true
			)
			return result == "arrived" or Sailing.stop()
		end
	end
	return Sailing.stop()
end

local function turns_back(legs: { Tile }): boolean
	local boat = Sailing.boat()
	if boat == nil then
		return false
	end
	local x, y = Sailing.position(boat)
	for _, leg in ipairs(legs) do
		local dx, dy = leg.x + 0.5 - x, leg.y + 0.5 - y
		if math.sqrt(dx * dx + dy * dy) >= Sailing.LOOKAHEAD then
			local want = Sailing.direction(Sailing.heading_to(dx, dy))
			return math.abs((want - Sailing.direction(boat.heading) + 8) % 16 - 8) >= Sailing.TURN_BACK
		end
	end
	return false
end

local function keep_route(legs: { Tile })
	local now = shown
	if now then
		now.legs, now.next = legs, 1
		DebugDraw.set(Sailing.SHOW_LAYER, paint)
	end
end

local function sail(to: Tile, options: SailOptions?): (boolean, string?)
	Sailing.apply_zoom()
	local arrive = options and options.arrive or Sailing.ARRIVE
	local within = options and options.within
	local halt = not (options and options.stop == false)
	local deadline = Host.time() + (options and options.timeout_ms or Sailing.SAIL_TIMEOUT_MS)
	if not Sailing.navigate() then
		return false, nil
	end
	local boat = Sailing.boat()
	local done = options and options.done
	if boat and (inside(boat, within) or done ~= nil and done(boat)) then
		return not halt or Sailing.stop(), nil
	end
	local start_x, start_y = math.huge, math.huge
	if boat then
		start_x, start_y = Sailing.position(boat)
	end
	local legs, why, hazards = plan(to)
	if legs == nil and not hazards and not Sailing.is_under_way() and leave_berth(to) then
		legs, why, hazards = plan(to)
	end
	local attempts = 0
	while attempts <= Sailing.ATTEMPTS do
		if legs and #legs > 0 and not Sailing.is_under_way() then
			legs, why, hazards = make_way(to, legs)
		end
		if legs == nil then
			Log.log("Sailing", `no sea route to {to.x},{to.y}: {why}`)
			Sailing.stop()
			return false, if hazards then why else nil
		end
		if #legs == 0 then
			return not halt or Sailing.stop(), nil
		end
		local track: Track = {}
		local underway = options and options.underway
		local result = follow(legs, arrive, within, deadline, underway, track, halt, done)
		if result == "arrived" then
			return true, nil
		end
		if result == "danger" then
			Log.log("Sailing", "steering around a hazard ahead")
			local fresh, fresh_why, fresh_hazards = plan(to)
			if fresh and among_creatures() and turns_back(fresh) then
				Log.log("Sailing", "already among the creatures; pushing on rather than turning back")
				keep_route(legs)
			else
				legs, why, hazards = fresh, fresh_why, fresh_hazards
			end
			continue
		elseif result == "hazard" then
			attempts += 1
			if not retreat(track, deadline) then
				break
			end
		elseif result == "overshot" then
			Log.log("Sailing", `sailed past {to.x},{to.y}; stopping to route back`)
			attempts += 1
			if not Sailing.stop() then
				break
			end
		elseif result == "failed" or not back_off(not lay_still(start_x, start_y)) then
			break
		else
			attempts += 1
		end
		legs, why, hazards = plan(to)
	end
	Log.log("Sailing", `didn't reach {to.x},{to.y}`)
	Sailing.stop()
	return false, nil
end

function Sailing.sail_to(to: Tile, options: SailOptions?): (boolean, string?)
	avoiding = options and options.avoid
	local sailed, blocked = sail(to, options)
	avoiding = nil
	hide()
	return sailed, blocked
end

return Sailing
