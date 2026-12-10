--!strict
local Camera = require("@volcren/camera")
local Chat = require("@volcren/chat")
local DebugDraw = require("@volcren/debug_draw")
local Draw = require("@volcren/draw")
local Geometry = require("@volcren/geometry")
local Host = require("@volcren/host")
local Interact = require("@volcren/interact")
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Mouse = require("@volcren/mouse")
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
	timeout_ms: number?,
	underway: (() -> ())?,
}

local Sailing = {}

Sailing.ABOARD_VARBIT = 19104
Sailing.AT_HELM_VARBIT = 19205
Sailing.MODE_VARBIT = 19175
Sailing.TRIM_WINDOW_VARBIT = 19111
Sailing.SPEED_BOOST_VARBIT = 19112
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
Sailing.HEADINGS = 2048
Sailing.DIRECTIONS = 16
Sailing.TILE = 128
Sailing.AIM_TILES = { 9, 7, 11, 6, 13, 5, 4 }
Sailing.AIM_SIDES = { 0, 1, -1, 2, -2 }
Sailing.AIM_ZOOM = 300
Sailing.ARRIVE = 3
Sailing.LOOKAHEAD = 6
Sailing.SHARP_TURN = 3
Sailing.SEGMENTS_AHEAD = 8
Sailing.STOP_DRIFT = 3
Sailing.STUCK_MS = 3600
Sailing.STUCK_TILES = 0.5
Sailing.LEAVE_MS = 15000
Sailing.REVERSE_MS = 2400
Sailing.SAIL_TIMEOUT_MS = 600000
Sailing.WAIT_MS = 2400
Sailing.POLL_MS = 120
Sailing.ATTEMPTS = 3
Sailing.TRIM_REACTION_MS = { 300, 1800 }
Sailing.SHARK_TILES = 6
Sailing.KRAKEN_TILES = 18
export type Hostile = { hit: number, radius: number }
Sailing.HOSTILE = {
	["Hammerhead shark"] = { hit = 7, radius = Sailing.SHARK_TILES },
	["Tiger shark"] = { hit = 9, radius = Sailing.SHARK_TILES },
	["Pygmy kraken"] = { hit = 10, radius = Sailing.KRAKEN_TILES },
	["Spined kraken"] = { hit = 14, radius = Sailing.KRAKEN_TILES },
	["Great white shark"] = { hit = 15, radius = Sailing.SHARK_TILES },
	["Armoured kraken"] = { hit = 18, radius = Sailing.KRAKEN_TILES },
	["Veiled kraken"] = { hit = 19, radius = Sailing.KRAKEN_TILES },
	["Vampyre kraken"] = { hit = 22, radius = Sailing.KRAKEN_TILES },
} :: { [string]: Hostile }
Sailing.BOAT_VARBIT = 18554
Sailing.KEEL_VARBIT = 19262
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
Sailing.ATTACK_TILES = 16
Sailing.CLEAR_TILES = 20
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
Sailing.RETREAT_TILES = 10
Sailing.ESCAPE = "Escape"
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

function Sailing.is_navigating(): boolean
	return Host.varbit(Sailing.AT_HELM_VARBIT) == 1
end

function Sailing.mode(): number?
	return (Host.varbit(Sailing.MODE_VARBIT))
end

function Sailing.is_under_way(): boolean
	local mode = Sailing.mode()
	return mode == Sailing.SAILING or mode == Sailing.REVERSING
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
		if Objects.interact(helm, Sailing.NAVIGATE, false, nil, nil, true) and wait(Sailing.is_navigating) then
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
	local button = control_button(option)
	if button == nil then
		Log.log("Sailing", `the {option} button isn't shown`)
		return false
	end
	local before = Sailing.mode()
	local id = panel.GROUP * 65536 + panel.CONTROLS
	if
		not Interact.with(button, option, function(entry: Host.MenuEntry): boolean
			return entry.id == id
		end, false)
	then
		Log.log("Sailing", `couldn't press {option}`)
		return false
	end
	if option == Sailing.RAISE_SPEED or option == Sailing.LOWER_SPEED then
		return true
	end
	if wait(function(): boolean
		return Sailing.mode() ~= before
	end) then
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
	return {
		x = math.floor(x + ahead_x * tiles - ahead_y * side),
		y = math.floor(y + ahead_y * tiles + ahead_x * side),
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

local function aim_at(direction: number, tiles: number, side: number): boolean?
	local boat = Sailing.boat()
	if boat == nil then
		return false
	end
	local tile = aim_tile(boat, direction, tiles, side)
	if Sailing.direction_to(boat, tile) ~= direction then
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
	if only_heading(entries) then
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
	for _, side in ipairs(Sailing.AIM_SIDES) do
		for _, tiles in ipairs(Sailing.AIM_TILES) do
			local result = aim_at(direction, tiles, side)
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

type Seen = { danger: Host.Danger, avoid: boolean, creature: boolean, color: Draw.Color, label: string }

local function seen(danger: Host.Danger, color: Draw.Color, label: string, avoid: boolean?, creature: boolean?): Seen
	return { danger = danger, avoid = avoid ~= false, creature = creature == true, color = color, label = label }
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
local pressing = false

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
			DebugDraw.label({ x = d.x + 0.5, y = d.y + 0.5 }, item.label, item.color, true)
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

local function sighted(): { Seen }
	local sights: { Seen } = {}
	local armour = Sailing.armour()
	for _, npc in ipairs(Host.npcs() or {}) do
		local hostile = Sailing.HOSTILE[npc.name]
		if hostile then
			local hit = hostile.hit
			local danger: Host.Danger = { x = npc.x, y = npc.y, radius = hostile.radius }
			if hit > armour and pressing then
				table.insert(sights, seen(danger, Sailing.HOSTILE_COLOR, `{npc.name}\npushing through`, false, true))
			elseif hit > armour then
				table.insert(
					sights,
					seen(danger, Sailing.HOSTILE_COLOR, `{npc.name}\nhits up to {hit - armour}`, true, true)
				)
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
		if item.avoid then
			table.insert(dangers, item.danger)
		end
	end
	return dangers
end

local function in_sight(): { Host.Danger }
	return avoided(sighted())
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
	local dangers = in_sight()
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
					return not Sailing.is_aboard()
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
	local legs, why = Host.sea_route(from, to, boat.hull, dangers)
	if legs == nil and not pressing then
		local calm: { Host.Danger } = {}
		for _, item in ipairs(sights) do
			if item.avoid and not item.creature then
				table.insert(calm, item.danger)
			end
		end
		local packed = Host.sea_route(from, to, boat.hull, calm)
		if packed then
			Log.log("Sailing", "no way around the creatures in sight; pushing through them")
			pressing = true
			legs, why = packed, nil
		end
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

local function leave_berth(to: Tile): boolean
	Log.log("Sailing", "reversing out to open sea")
	if not Sailing.control(Sailing.REVERSE) then
		return false
	end
	local clear = wait(function(): boolean
		return Sailing.route(to) ~= nil
	end, Sailing.LEAVE_MS)
	return Sailing.stop() and clear
end

local function back_off(): boolean
	Log.log("Sailing", "the boat is stuck; backing off")
	if not Sailing.stop() or not Sailing.control(Sailing.REVERSE) then
		return false
	end
	Host.sleep(Random.int(Sailing.REVERSE_MS, Sailing.REVERSE_MS * 3 // 2))
	return Sailing.stop()
end

local function pursue(line: { Point }, x: number, y: number, from: number): (number, Point)
	local best, segment, along = math.huge, from, 0
	for i = from, math.min(from + Sailing.SEGMENTS_AHEAD, #line - 1) do
		local a, b = line[i], line[i + 1]
		local dx, dy = b.x - a.x, b.y - a.y
		local length = dx * dx + dy * dy
		local t = if length == 0 then 1 else math.clamp(((x - a.x) * dx + (y - a.y) * dy) / length, 0, 1)
		local gap = (x - a.x - dx * t) ^ 2 + (y - a.y - dy * t) ^ 2
		if gap < best then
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

local function danger_ahead(line: { Point }, segment: number, x: number, y: number): boolean
	local goal = line[#line]
	for _, danger in ipairs(in_sight()) do
		local cx, cy = danger.x + 0.5, danger.y + 0.5
		local clear = danger.radius + 1
		if
			math.sqrt((cx - x) ^ 2 + (cy - y) ^ 2) > clear
			and math.sqrt((cx - goal.x) ^ 2 + (cy - goal.y) ^ 2) > clear
		then
			local from: Point = { x = x, y = y }
			for i = segment + 1, #line do
				if segment_gap(cx, cy, from, line[i]) < danger.radius then
					return true
				end
				from = line[i]
			end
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
type Outcome = "arrived" | "stuck" | "danger" | "hazard" | "attacked" | "clear" | "failed"

local function attacker(x: number, y: number, within: number): Host.Npc?
	local nearest, best = nil, within
	local armour = Sailing.armour()
	for _, npc in ipairs(Host.npcs() or {}) do
		local gap = math.sqrt((npc.x + 0.5 - x) ^ 2 + (npc.y + 0.5 - y) ^ 2)
		if Sailing.harms(npc.name, armour) and gap <= best then
			nearest, best = npc, gap
		end
	end
	return nearest
end

local function boat_hp(): number?
	local hp = sidepanel().hp()
	return hp
end

local function follow(
	legs: { Tile },
	arrive: number,
	deadline: number,
	underway: (() -> ())?,
	track: Track
): (Outcome, Host.Npc?)
	local goal = legs[#legs]
	local aimed: number? = nil
	local boat = Sailing.boat()
	if boat == nil then
		return "failed", nil
	end
	local mark_x, mark_y = Sailing.position(boat)
	local line: { Point } = { { x = mark_x, y = mark_y } }
	for _, leg in ipairs(legs) do
		table.insert(line, { x = leg.x + 0.5, y = leg.y + 0.5 })
	end
	local segment = 1
	local since = last_uid()
	local hp = boat_hp()
	local marked = Host.time()
	local turned = Host.time()
	local last_heading = boat.heading
	while Host.time() < deadline do
		boat = Sailing.boat()
		if boat == nil then
			return "failed", nil
		end
		if distance(boat, goal) <= arrive + Sailing.STOP_DRIFT then
			return if Sailing.stop() then "arrived" else "failed", nil
		end
		local x, y = Sailing.position(boat)
		local last = track[#track]
		if last == nil or math.sqrt((x - last.x) ^ 2 + (y - last.y) ^ 2) >= 1 then
			table.insert(track, { x = x, y = y })
		end
		local warning = warned(since)
		if warning then
			Log.log("Sailing", `ran into a hazard: {Chat.clean(warning)}`)
			return "hazard", nil
		end
		local now_hp = boat_hp()
		if pressing then
			if attacker(x, y, Sailing.CLEAR_TILES) == nil then
				pressing = false
				return "clear", nil
			end
		elseif hp and now_hp and now_hp < hp then
			local npc = attacker(x, y, Sailing.ATTACK_TILES)
			if npc then
				return "attacked", npc
			end
		end
		hp = now_hp
		local target: Point
		segment, target = pursue(line, x, y, segment)
		passed(segment)
		if danger_ahead(line, segment, x, y) then
			return "danger", nil
		end
		local want = Sailing.direction(Sailing.heading_to(target.x - x, target.y - y))
		local turn = math.abs((want - Sailing.direction(boat.heading) + 8) % 16 - 8)
		if want ~= aimed then
			steer(target)
			if not Sailing.set_heading(want) then
				return "failed", nil
			end
			aimed = want
			if turn >= Sailing.SHARP_TURN and Sailing.mode() == Sailing.SAILING and not Sailing.stop() then
				return "failed", nil
			end
			turned = Host.time()
		elseif Sailing.mode() ~= Sailing.SAILING then
			if Sailing.direction(boat.heading) == want then
				if not Sailing.control(Sailing.SET_SAILS) then
					return "failed", nil
				end
				marked = Host.time()
			elseif boat.heading ~= last_heading then
				turned = Host.time()
			elseif Host.time() - turned >= Sailing.STUCK_MS then
				return "stuck", nil
			end
		end
		last_heading = boat.heading
		if Sailing.mode() == Sailing.SAILING and Sailing.can_trim() then
			Sailing.trim()
		end
		if math.sqrt((x - mark_x) ^ 2 + (y - mark_y) ^ 2) >= Sailing.STUCK_TILES then
			mark_x, mark_y, marked = x, y, Host.time()
		elseif Sailing.mode() == Sailing.SAILING and Host.time() - marked >= Sailing.STUCK_MS then
			return "stuck", nil
		end
		if underway then
			underway()
		end
		Random.sleep(Sailing.POLL_MS * 3, Sailing.POLL_MS * 5)
	end
	return "failed", nil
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
			local result = follow({ { x = math.floor(back.x), y = math.floor(back.y) } }, 1, deadline, nil, {})
			return result == "arrived" or Sailing.stop()
		end
	end
	return Sailing.stop()
end

local function sail(to: Tile, options: SailOptions?): (boolean, string?)
	pressing = false
	local arrive = options and options.arrive or Sailing.ARRIVE
	local deadline = Host.time() + (options and options.timeout_ms or Sailing.SAIL_TIMEOUT_MS)
	if not Sailing.navigate() then
		return false, nil
	end
	local legs, why, hazards = plan(to)
	if legs == nil and not hazards and not Sailing.is_under_way() and leave_berth(to) then
		legs, why, hazards = plan(to)
	end
	local attempts = 0
	while attempts <= Sailing.ATTEMPTS do
		if legs == nil then
			Log.log("Sailing", `no sea route to {to.x},{to.y}: {why}`)
			Sailing.stop()
			return false, if hazards then why else nil
		end
		if #legs == 0 then
			return Sailing.stop(), nil
		end
		local track: Track = {}
		local underway = options and options.underway
		local result, npc = follow(legs, arrive, deadline, underway, track)
		if result == "arrived" then
			return true, nil
		end
		if result == "danger" then
			Log.log("Sailing", "steering around a hazard ahead")
		elseif result == "hazard" then
			attempts += 1
			if not retreat(track, deadline) then
				break
			end
		elseif result == "attacked" and npc then
			Log.log("Sailing", `pushing through: a {npc.name} is attacking the boat`)
			pressing = true
		elseif result == "clear" then
			Log.log("Sailing", "clear of the creatures; routing around them again")
		elseif result == "failed" or not back_off() then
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
	local sailed, blocked = sail(to, options)
	hide()
	return sailed, blocked
end

return Sailing
