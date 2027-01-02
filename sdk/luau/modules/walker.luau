--!strict
local Host = require("@volcren/host")
local game_state = Host.game_state
local scene_route = Host.scene_route
local nav_plan = Host.nav_plan
local server_tile = Host.server_tile
local movement = Host.movement
local sleep = Host.sleep
local time = Host.time
local Biometrics = require("@volcren/biometrics")
local Camera = require("@volcren/camera")
local DebugDraw = require("@volcren/debug_draw")
local Draw = require("@volcren/draw")
local Geometry = require("@volcren/geometry")
local Log = require("@volcren/log")
local Minimap = require("@volcren/minimap")
local Minimenu = require("@volcren/minimenu")
local Mouse = require("@volcren/mouse")
local Player = require("@volcren/player")
local Projection = require("@volcren/projection")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Track = require("@volcren/track")
type Tile = Projection.Tile
type NavTile = Host.NavTile
type NavPlan = Host.NavPlan
type NavAction = Host.NavAction
type NavLoc = Host.NavLoc

local Walker = {}

local function lazy(path: string): any
	return (require :: any)(path)
end

Walker.DEBUG = false

local function debug(text: string)
	if Walker.DEBUG then
		Log.log("Walker", text)
	end
end

function Walker.position(): { x: number, y: number, plane: number? }?
	local state = game_state()
	local p = state.position
	if p == nil then
		return nil
	end
	return { x = p.x, y = p.y, plane = p.plane }
end

function Walker.relative(dx: number, dy: number): Tile?
	local me = Walker.position()
	if me == nil then
		return nil
	end
	return { x = me.x + dx, y = me.y + dy }
end

function Walker.path(to: Tile, from: Tile?): { Tile }?
	local start = from or Walker.position()
	if start == nil then
		return nil
	end
	return Host.find_path(start, to)
end

function Walker.route(to: Tile, from: Tile?): (Host.SceneRoute?, string?)
	local start = from or Walker.position()
	if start == nil then
		return nil, "the player's position can't be read"
	end
	return scene_route(start, to)
end

local function click_step(to: Tile, here: Tile): { Tile }
	local route = scene_route({ x = here.x, y = here.y }, { x = to.x, y = to.y })
	return if route then route.tiles else {}
end

Walker.ROUTE_COLOR = Draw.color(255, 214, 0, 255)
Walker.ROUTE_JUMPED_COLOR = Draw.color(255, 214, 0, 70)
Walker.ROUTE_END_COLOR = Draw.color(0, 230, 118, 255)
Walker.ROUTE_SHORT_COLOR = Draw.color(255, 23, 68, 255)

Walker.ROUTE_FLAG_MS = 1200
Walker.ROUTE_REPAINT_MS = 100

local shown_route: Tile? = nil
local route_tiles: { Tile } = {}
local checked_tick: number? = nil
local frozen_at = 0
local painted_at = 0

function Walker.hide_route()
	shown_route, route_tiles = nil, {}
	DebugDraw.set("walker route", nil)
end

local function freeze_route(target: Tile, from: Tile?)
	local route = Walker.route(target, from or server_tile())
	if route == nil then
		Walker.hide_route()
		return
	end
	shown_route, frozen_at = target, Host.time()
	local tiles = route.tiles
	route_tiles = tiles
	local last = #tiles
	local running = Player.is_running()
	local function jumped(i: number): boolean
		return i < last and running and i % 2 == 0
	end
	local passed = 1
	DebugDraw.set("walker route", function()
		local me = Walker.position()
		if me then
			for i = passed + 1, last do
				if tiles[i].x == me.x and tiles[i].y == me.y then
					passed = i
					break
				end
			end
		end
		for _, faded in ipairs({ true, false }) do
			for i = passed + 1, last do
				if jumped(i) == faded then
					local color = if faded
						then Walker.ROUTE_JUMPED_COLOR
						elseif i < last then Walker.ROUTE_COLOR
						elseif route.reached then Walker.ROUTE_END_COLOR
						else Walker.ROUTE_SHORT_COLOR
					DebugDraw.outline({ tiles[i] }, color)
				end
			end
		end
	end)
end

local function on_route(tile: Tile): boolean
	for _, t in ipairs(route_tiles) do
		if t.x == tile.x and t.y == tile.y then
			return true
		end
	end
	return false
end

local function correct_route(target: Tile)
	local moved = Host.movement()
	if moved == nil or moved.moved_tick == checked_tick then
		return
	end
	checked_tick = moved.moved_tick
	if on_route(moved) then
		return
	end
	freeze_route(target, { x = moved.from_x, y = moved.from_y })
	if not on_route(moved) then
		freeze_route(target, { x = moved.x, y = moved.y })
	end
end

function Walker.show_route()
	local target = if DebugDraw.on() then Player.destination() else nil
	if target and shown_route and shown_route.x == target.x and shown_route.y == target.y then
		correct_route(target)
	end
	if target == nil and shown_route ~= nil and Host.time() - frozen_at < Walker.ROUTE_FLAG_MS then
		DebugDraw.render()
	elseif target == nil then
		Walker.hide_route()
	elseif shown_route == nil or shown_route.x ~= target.x or shown_route.y ~= target.y then
		freeze_route(target)
	elseif Host.time() - painted_at >= Walker.ROUTE_REPAINT_MS then
		painted_at = Host.time()
		DebugDraw.render()
	end
end

Walker.CAMERA_TARGET_COLOR = Draw.color(255, 64, 255, 255)
Walker.CAMERA_LINE_COLOR = Draw.color(255, 64, 255, 128)
Walker.STEP_COLOR = Draw.color(64, 160, 255, 255)

type Point = { x: number, y: number }

local camera_aim: Point? = nil
local steps: { Tile } = {}
local camera_shown = false

local function paint_camera()
	local aim = camera_aim
	local me = Walker.position()
	if aim and me then
		DebugDraw.line(me, aim, Walker.CAMERA_LINE_COLOR, 3)
		local tile = { x = math.round(aim.x), y = math.round(aim.y) }
		DebugDraw.outline({ tile }, Walker.CAMERA_TARGET_COLOR, 2)
		DebugDraw.label(tile, "Camera\ntarget", Walker.CAMERA_TARGET_COLOR, true)
	end
	for i, step in ipairs(steps) do
		DebugDraw.outline({ step }, Walker.STEP_COLOR, 2)
		DebugDraw.label(step, `Step {i}`, Walker.STEP_COLOR, true)
	end
end

local function hide_camera()
	camera_aim, steps, camera_shown = nil, {}, false
	DebugDraw.set("walker camera", nil)
end

local function show_camera()
	if not DebugDraw.on() then
		if camera_shown then
			hide_camera()
		end
		return
	end
	if not camera_shown then
		camera_shown = true
		painted_at = Host.time()
		DebugDraw.set("walker camera", paint_camera)
	elseif Host.time() - painted_at >= Walker.ROUTE_REPAINT_MS then
		painted_at = Host.time()
		DebugDraw.render()
	end
end

Walker.WALK_MS_PER_TILE = 600
Walker.RUN_MS_PER_TILE = 300

local function ms_per_tile(): number
	return if Player.is_running() then Walker.RUN_MS_PER_TILE else Walker.WALK_MS_PER_TILE
end

local function tile_centre(t: Tile, base_x: number, base_y: number): (number, number)
	return (t.x - base_x) * Projection.TILE + Projection.TILE / 2,
		(t.y - base_y) * Projection.TILE + Projection.TILE / 2
end

function Walker.ahead(ms: number): Host.FinePoint?
	local state = game_state()
	local p = state.position
	if p == nil then
		return nil
	end
	local flag: Tile? = state.destination
	if flag == nil then
		local server = Host.server_tile()
		flag = if server and server.steps > 0 then { x = server.x, y = server.y } else nil
	end
	if flag == nil or ms <= 0 then
		return { x = 0, y = 0 }
	end
	local route = scene_route({ x = p.x, y = p.y }, flag)
	local tiles = if route and #route.tiles > 0 then route.tiles else { flag }
	local base_x = p.x - p.local_x // Projection.TILE
	local base_y = p.y - p.local_y // Projection.TILE
	local x, y = p.local_x, p.local_y
	local first = 1
	if #tiles >= 2 then
		local ax, ay = tile_centre(tiles[1], base_x, base_y)
		local bx, by = tile_centre(tiles[2], base_x, base_y)
		if (ax - x) * (bx - ax) + (ay - y) * (by - ay) < 0 then
			first = 2
		end
	end
	local budget = ms * Projection.TILE / ms_per_tile()
	for i = first, #tiles do
		local tx, ty = tile_centre(tiles[i], base_x, base_y)
		local step = math.max(math.abs(tx - x), math.abs(ty - y))
		if step >= budget then
			local f = budget / step
			x, y = x + (tx - x) * f, y + (ty - y) * f
			break
		end
		x, y = tx, ty
		budget -= step
	end
	return { x = x - p.local_x, y = y - p.local_y }
end

local function quad_on_screen(quad: Geometry.Quad, view: Geometry.Box?, blockers: { Geometry.Box }?): boolean
	local visible = Toplevel.is_visible(Geometry.Quad.mean(quad), view, blockers)
	for _, c in ipairs(Geometry.Quad.corners(quad)) do
		visible = visible and Toplevel.is_visible(c, view, blockers)
	end
	return visible
end

Walker.SCREEN_PADDING = 0.10

local function walk_view(): Geometry.Box?
	local view = Toplevel.viewport()
	if view == nil then
		return nil
	end
	local px = math.round((view.x2 - view.x1) * Walker.SCREEN_PADDING)
	local py = math.round((view.y2 - view.y1) * Walker.SCREEN_PADDING)
	return Geometry.Box.new(view.x1 + px, view.y1 + py, view.x2 - px, view.y2 - py)
end

local function quad_walkable(quad): boolean
	return quad_on_screen(quad, walk_view(), Toplevel.blockers())
end

function Walker.on_screen(tile: Tile): boolean
	local quad = Projection.tile(tile)
	return quad ~= nil and quad_walkable(quad)
end

Walker.HOVER_ATTEMPTS = 2
Walker.MENU_WAIT_MS = 100
Walker.MENU_CATCHUP_MS = 400
Walker.SCREEN_FALLBACKS = 2
Walker.WALK_HERE_MAX_ROW = 14

local function is_walk_here(entry: Host.MenuEntry): boolean
	return string.find(string.lower(entry.option), "^walk here") ~= nil
end

local function walks_elsewhere(entry: Host.MenuEntry, tile: Tile): boolean
	return is_walk_here(entry) and entry.x >= 0 and (entry.x ~= tile.x or entry.y ~= tile.y)
end

local function same_entry(a: Host.MenuEntry, b: Host.MenuEntry): boolean
	return a.option == b.option and a.id == b.id and a.x == b.x and a.y == b.y
end

local function select_walk_here(tile: Tile): boolean
	local at = Mouse.position()
	if at == nil then
		return false
	end
	Mouse.click(at, "right")
	Random.sleep(80, 200)
	local entries = Minimenu.entries()
	local index: number? = nil
	if entries then
		for i, entry in ipairs(entries) do
			if is_walk_here(entry) then
				index = if walks_elsewhere(entry, tile) then nil else i
				break
			end
		end
	end
	local row = if index and index <= Walker.WALK_HERE_MAX_ROW then Minimenu.row(index) else nil
	if row == nil then
		Minimenu.close()
		return false
	end
	Mouse.click(row)
	return true
end

Walker.CLICK_LEAD_MS = 80

local function quad_ahead(tile: Tile, lead_ms: number): Geometry.Quad?
	local shift = Walker.ahead(lead_ms)
	local base = Projection.base()
	if shift == nil or base == nil or (shift.x == 0 and shift.y == 0) then
		return Projection.tile(tile)
	end
	local x, y = (tile.x - base.x) * Projection.TILE, (tile.y - base.y) * Projection.TILE
	local corners = Projection.shifted({
		{ x = x, y = y, z = 0 },
		{ x = x, y = y + Projection.TILE, z = 0 },
		{ x = x + Projection.TILE, y = y + Projection.TILE, z = 0 },
		{ x = x + Projection.TILE, y = y, z = 0 },
	}, shift)
	if corners == nil or #corners < 4 then
		return nil
	end
	return Geometry.Quad.new(corners[1], corners[2], corners[3], corners[4])
end

local function aim_quad(tile: Tile): Geometry.Quad?
	local quad = Projection.tile(tile)
	if quad == nil or not Player.in_transit() then
		return quad
	end
	local lead = Mouse.travel_ms(Geometry.Quad.mean(quad)) + Walker.CLICK_LEAD_MS
	return quad_ahead(tile, lead) or quad
end

local function halves(quad: Geometry.Quad): { Geometry.Polygon }
	local c = Geometry.Quad.corners(quad)
	return { { c[1], c[2], c[3] }, { c[1], c[3], c[4] } }
end

Walker.TAP_INSET = 0.3

local function inset(quad: Geometry.Quad): Geometry.Quad
	local c = Geometry.Quad.mean(quad)
	local function pull(p: Geometry.Point): Geometry.Point
		return Geometry.Point.new(p.x + (c.x - p.x) * Walker.TAP_INSET, p.y + (c.y - p.y) * Walker.TAP_INSET)
	end
	return Geometry.Quad.new(pull(quad.top), pull(quad.right), pull(quad.bottom), pull(quad.left))
end

local function half_under_mouse(quad: Geometry.Quad): number?
	local at = Mouse.position()
	if at == nil then
		return nil
	end
	for i, tri in ipairs(halves(quad)) do
		if Geometry.Triangle.contains(tri, at) then
			return i
		end
	end
	return nil
end

local function npc_on(tile: Tile): boolean
	local all = Host.npcs()
	if all == nil or #all == 0 then
		return false
	end
	local indices: { number } = {}
	for _, npc in ipairs(all) do
		table.insert(indices, npc.index)
	end
	local sizes: { [number]: number } = Host.npc_sizes(indices) or {}
	for _, npc in ipairs(all) do
		if npc.name == "" then
			continue
		end
		local n: number = sizes[npc.index] or 1
		local west = npc.x - npc.local_x // 128 + math.floor((npc.local_x - n * 64) / 128 + 0.5)
		local south = npc.y - npc.local_y // 128 + math.floor((npc.local_y - n * 64) / 128 + 0.5)
		if tile.x >= west and tile.x < west + n and tile.y >= south and tile.y < south + n then
			return true
		end
	end
	return false
end

local function click_projected(
	tile: Tile,
	accept: ((Host.MenuEntry) -> boolean)?,
	menu: boolean?,
	half: number?,
	central: boolean?,
	takes: ((Tile) -> boolean)?
): (boolean, number, Tile?)
	local used = half or math.random(1, 2)
	local elsewhere: Tile? = nil
	local judged: { [string]: boolean } = {}
	local function redirects(to: Tile): boolean
		if takes == nil then
			return false
		end
		local key = `{to.x},{to.y}`
		if judged[key] == nil then
			judged[key] = takes(to) and not npc_on(to)
		end
		return judged[key]
	end
	local phase_start = Host.time()
	local phases: { string } = {}
	local quad = Projection.tile(tile)
	if quad == nil then
		Log.log("Walker", `tile {tile.x},{tile.y} can't be projected`)
		return false, used, nil
	end
	if not quad_walkable(quad) then
		Log.log("Walker", `tile {tile.x},{tile.y} is off the game view or behind the interface`)
		return false, used, nil
	end
	if half == nil then
		used = half_under_mouse(quad) or used
	end
	local walkable = false
	local left_walks = false
	local view, blockers = walk_view(), Toplevel.blockers()
	local function visible(p: Geometry.Point): boolean
		return Toplevel.is_visible(Geometry.Point.new(math.round(p.x), math.round(p.y)), view, blockers)
	end
	for attempt = 1, Walker.HOVER_ATTEMPTS do
		if attempt > 1 then
			used = 3 - used
		end
		local old, from = Minimenu.left_click(), Mouse.position()
		local followed, why = Track.hover(function(): { Geometry.Polygon }?
			local now = Projection.tile(tile)
			return if now then halves(if central then inset(now) else now) else nil
		end, used, visible, nil, nil, if central then Track.central_spot(used) else nil)
		if not followed then
			Log.log("Walker", `couldn't keep the mouse on tile {tile.x},{tile.y} ({why})`)
			return false, used, nil
		end
		table.insert(phases, `hover{attempt} {math.floor(Host.time() - phase_start)}`)
		local arrived, to = Host.time(), Mouse.position()
		local moved = from ~= nil and to ~= nil and (from.x ~= to.x or from.y ~= to.y)
		while true do
			local top = Minimenu.left_click()
			elsewhere = if top and walks_elsewhere(top, tile) then { x = top.x, y = top.y } else nil
			local goes = elsewhere == nil or redirects(elsewhere :: Tile)
			if top and goes and (is_walk_here(top) or (accept and accept(top))) then
				walkable, left_walks = true, is_walk_here(top)
				break
			end
			local behind = moved and (top == nil or (old ~= nil and same_entry(top, old)))
			if Host.time() - arrived >= (if behind then Walker.MENU_CATCHUP_MS else Walker.MENU_WAIT_MS) then
				break
			end
			sleep(25)
		end
		table.insert(phases, `menu {walkable} {math.floor(Host.time() - phase_start)}`)
		local still = Projection.tile(tile)
		local at = Mouse.position()
		local landing = if still and central then inset(still) else still
		if walkable and not (landing and at and Geometry.Quad.contains(landing, at)) then
			debug(`the mouse slid off {tile.x},{tile.y} while the menu caught up`)
			walkable = false
		end
		if walkable then
			break
		end
	end
	if walkable and left_walks and npc_on(tile) then
		debug(`an NPC stands on {tile.x},{tile.y}, so it isn't left-clicked`)
		walkable = false
	end
	local walked: Tile = elsewhere or tile
	local before = Minimenu.clicked()
	if walkable then
		local q0 = Projection.tile(tile)
		local t0 = Host.time()
		local m0 = Mouse.position()
		Mouse.click(nil)
		local q1 = Projection.tile(tile)
		local dt = Host.time() - t0
		if q0 and q1 and m0 then
			local c0, c1 = Geometry.Quad.mean(q0), Geometry.Quad.mean(q1)
			local edge = Geometry.Point.distance(m0, Geometry.Quad.nearest_edge(q0, m0))
			local size = Geometry.Point.distance(q0.top, q0.bottom)
			table.insert(
				phases,
				`edge {math.floor(edge)} of {math.floor(size)}px, slid {math.floor(Geometry.Point.distance(c0, c1))}px in {math.floor(
					dt
				)} ms, mouse off centre {math.floor(m0.x - c0.x)},{math.floor(m0.y - c0.y)} slide {math.floor(
					c1.x - c0.x
				)},{math.floor(c1.y - c0.y)}`
			)
		end
		table.insert(phases, `pressed {math.floor(Host.time() - phase_start)}`)
	elseif elsewhere then
		Log.log("Walker", `"Walk here" on {tile.x},{tile.y} leads to {elsewhere.x},{elsewhere.y}`)
		return false, used, elsewhere
	elseif menu == false or not select_walk_here(tile) then
		return false, used, nil
	end
	if before ~= nil then
		local clicked = Minimenu.wait_click(before)
		if clicked == nil then
			return false, used, nil
		end
		local entry = clicked.entry
		if not (is_walk_here(entry) or (accept and accept(entry))) then
			Log.log(
				"Walker",
				`the click on {tile.x},{tile.y} picked {entry.option} {(string.gsub(entry.target, "<[^>]+>", ""))}, not Walk here`
			)
			return false, used, nil
		end
		if is_walk_here(entry) and entry.x >= 0 then
			walked = { x = entry.x, y = entry.y }
		end
		if walks_elsewhere(entry, tile) then
			debug(`the click on {tile.x},{tile.y} walked to {entry.x},{entry.y}`)
		end
	end
	table.insert(phases, `seen {math.floor(Host.time() - phase_start)}`)
	debug(`ProbePhases {tile.x},{tile.y}: {table.concat(phases, ", ")}`)
	if elsewhere then
		Log.log(
			"Walker",
			`"Walk here" on {tile.x},{tile.y} leads to {elsewhere.x},{elsewhere.y}, further along the way, so it was clicked`
		)
	end
	if DebugDraw.on() then
		freeze_route(walked)
	end
	return true, used, elsewhere
end

Walker.CLICK_CHECK_MS = 700

local function walk_destination(tile: Tile): Tile?
	local deadline = Host.time() + Walker.CLICK_CHECK_MS
	while Host.time() < deadline do
		local dest = Player.destination()
		if dest then
			return dest
		end
		local me = Walker.position()
		if me and me.x == tile.x and me.y == tile.y then
			return nil
		end
		sleep(30)
	end
	return nil
end

local function reveal_tile(tile: Tile)
	local zoom = Camera.zoom()
	if zoom == nil or Walker.on_screen(tile) then
		return
	end
	local farthest = Camera.ZOOM_MIN + Random.int(0, 40)
	for _, to in ipairs({ math.round((zoom + farthest) / 2), farthest }) do
		if to < zoom - Camera.zoom_tolerance then
			Camera.set_zoom(to)
			zoom = Camera.zoom() or to
			if Walker.on_screen(tile) then
				return
			end
		end
	end
end

Walker.MINIMAP_AFTER = 3
Walker.NEARBY_DETOUR = 2
Walker.TURN_MIN_DEGREES = 15
Walker.TURN_MAX_DEGREES = 40

local function turn_a_little(): boolean
	local facing = Camera.yaw_degrees()
	if facing == nil or not Camera.face_enabled then
		return false
	end
	local by = Random.int(Walker.TURN_MIN_DEGREES, Walker.TURN_MAX_DEGREES) * (if Random.chance(0.5) then 1 else -1)
	debug(`turning the camera {by} deg to click again`)
	return Camera.set_yaw_degrees(facing + by)
end

function Walker.click_tile(tile: Tile): boolean
	Camera.face(tile)
	reveal_tile(tile)
	local function arrives(): boolean
		local dest = walk_destination(tile)
		if dest and (dest.x ~= tile.x or dest.y ~= tile.y) then
			Log.log("Walker", `the click walks to {dest.x},{dest.y}, not {tile.x},{tile.y}`)
			return false
		end
		return true
	end
	local walked = false
	for try = 0, Walker.MINIMAP_AFTER do
		if try > 0 then
			turn_a_little()
			reveal_tile(tile)
		end
		local ok, half, elsewhere = click_projected(tile)
		if not ok and elsewhere == nil then
			return walked
		end
		walked = walked or ok
		if ok and arrives() then
			return true
		end
		if ok and click_projected(tile, nil, nil, 3 - half) and arrives() then
			return true
		end
	end
	if Walker.on_minimap(tile) then
		Log.log("Walker", `clicking {tile.x},{tile.y} on the minimap`)
		return Walker.click_minimap(tile) or walked
	end
	return walked
end

function Walker.tap_tile(tile: Tile, menu: boolean?): boolean
	local ok = click_projected(tile, nil, menu == true, nil, true)
	return ok
end

Walker.ARRIVAL_TAP_MS = 1800

function Walker.tap_tile_on(tile: Tile, ready: () -> boolean?, timeout_ms: number?): boolean
	local quad = Projection.tile(tile)
	if quad == nil or not quad_walkable(quad) then
		Log.log("Walker", `tile {tile.x},{tile.y} is off the game view or behind the interface`)
		return false
	end
	local half = half_under_mouse(quad) or math.random(1, 2)
	local view, blockers = walk_view(), Toplevel.blockers()
	local followed, why = Track.follow(
		function(): { Geometry.Polygon }?
			local now = Projection.tile(tile)
			return if now then halves(inset(now)) else nil
		end,
		half,
		ready,
		timeout_ms or Walker.ARRIVAL_TAP_MS,
		function(p: Geometry.Point): boolean
			return Toplevel.is_visible(Geometry.Point.new(math.round(p.x), math.round(p.y)), view, blockers)
		end,
		Track.central_spot(half)
	)
	if not followed then
		if why == "cancelled" then
			return false
		end
		Log.log("Walker", `couldn't follow tile {tile.x},{tile.y} until it was time to click ({why})`)
		return false
	end
	local ok = click_projected(tile, nil, false, half, true)
	return ok
end

function Walker.hover_tile_async(tile: Tile, at: Tile?): boolean
	local quad = if at then Projection.tile(tile, nil, at) else aim_quad(tile)
	if quad == nil or not quad_walkable(quad) then
		return false
	end
	Mouse.move_async(quad)
	return true
end

local function wait_arrival(tile: Tile, timeout_ms: number?): boolean
	local timeout = timeout_ms or 10000
	local waited = 0
	while waited < timeout do
		local me = Walker.position()
		if me == nil then
			return false
		end
		Walker.show_route()
		if me.x == tile.x and me.y == tile.y then
			return true
		end
		sleep(100)
		waited += 100
	end
	return false
end

function Walker.wait_arrival(tile: Tile, timeout_ms: number?): boolean
	local arrived = wait_arrival(tile, timeout_ms)
	Walker.hide_route()
	return arrived
end

function Walker.walk_tile(tile: Tile, timeout_ms: number?): boolean
	return Walker.click_tile(tile) and Walker.wait_arrival(tile, timeout_ms)
end

function Walker.distance(a: Tile, b: Tile): number
	return math.max(math.abs(a.x - b.x), math.abs(a.y - b.y))
end

Walker.MINIMAP_REACH = 0.8
Walker.MINIMAP_ZOOM_MIN = 4
Walker.MINIMAP_ZOOM_HIGHER_CHANCE = 0.25
Walker.SHORTER_CHANCE = 0.2
Walker.SHORTER_MAX = 4
Walker.SCENE_SETTLE_MS = 400
Walker.SCREEN_REACH = 30

Walker.SCENE_TILES = 104
Walker.SCENE_MARGIN = 2

local function in_scene(t: Tile, base: Tile): boolean
	local x, y, last = t.x - base.x, t.y - base.y, Walker.SCENE_TILES - 1 - Walker.SCENE_MARGIN
	return x >= Walker.SCENE_MARGIN and y >= Walker.SCENE_MARGIN and x <= last and y <= last
end

local function scene_base(): string
	local p = game_state().position
	if p == nil then
		return ""
	end
	return `{p.x - p.local_x // 128},{p.y - p.local_y // 128}`
end

local function minimap_point(tile: Tile): Geometry.Point?
	local map = Minimap.widget()
	local p = Minimap.tile_to_point(tile)
	if map == nil or p == nil then
		return nil
	end
	local center = Geometry.Point.new(map.x + map.width / 2, map.y + map.height / 2)
	if Geometry.Point.distance(p, center) > map.width / 2 * Walker.MINIMAP_REACH then
		return nil
	end
	return p
end

function Walker.on_minimap(tile: Tile): boolean
	return minimap_point(tile) ~= nil
end

local function ensure_minimap_zoom(): boolean
	local zoom = Minimap.zoom()
	if zoom == nil then
		return false
	end
	if zoom >= Walker.MINIMAP_ZOOM_MIN then
		return true
	end
	local target = Walker.MINIMAP_ZOOM_MIN
	if Biometrics.random_boolean(Walker.MINIMAP_ZOOM_HIGHER_CHANCE) then
		target = Random.int(Walker.MINIMAP_ZOOM_MIN + 1, Minimap.ZOOM_MAX)
	end
	return Minimap.set_zoom(target)
end

function Walker.click_minimap(tile: Tile): boolean
	if not ensure_minimap_zoom() then
		Log.log("Walker", "couldn't set the minimap zoom")
		return false
	end
	local p = minimap_point(tile)
	if p == nil then
		Log.log("Walker", `tile {tile.x},{tile.y} isn't on the minimap`)
		return false
	end
	Mouse.click(Geometry.Circle.new(p.x, p.y, 2))
	for _ = 1, 24 do
		if Player.destination() ~= nil then
			if DebugDraw.on() then
				freeze_route(tile)
			end
			return true
		end
		sleep(50)
	end
	Log.log("Walker", "the client didn't start walking after the minimap click")
	return false
end

local function line(a: Tile, b: Tile): { Tile }
	local steps = Walker.distance(a, b)
	local tiles: { Tile } = {}
	for i = 0, steps do
		local t = if steps == 0 then 0 else i / steps
		table.insert(tiles, { x = math.round(a.x + (b.x - a.x) * t), y = math.round(a.y + (b.y - a.y) * t) })
	end
	return tiles
end

Walker.STEER_TILES = 30
Walker.STEER_MIN_DEGREES = 20
Walker.STEER_NOISE_DEGREES = 4

local function camera_target(tiles: { NavTile }, from: number, to: number, at: NavTile): Point?
	local p = game_state().position
	if p == nil or from > to then
		return nil
	end
	local base = { x = p.x - p.local_x // Projection.TILE, y = p.y - p.local_y // Projection.TILE }
	local sx, sy, n = 0, 0, 0
	for i = from, math.min(to, from + Walker.STEER_TILES - 1) do
		local t = tiles[i]
		if t.plane ~= at.plane or Walker.distance(t, at) > Walker.SCREEN_REACH or not in_scene(t, base) then
			break
		end
		sx += t.x
		sy += t.y
		n += 1
	end
	if n == 0 then
		return nil
	end
	return { x = sx / n, y = sy / n }
end

Walker.LOW_PITCH = 400

local function steer(
	tiles: { NavTile },
	from: number,
	to: number,
	at: NavTile,
	force: boolean,
	async: boolean?
): boolean
	if not Camera.face_enabled then
		return false
	end
	local pitch = Camera.pitch()
	local low = pitch ~= nil and pitch < Camera.PITCH_MAX - Walker.LOW_PITCH
	local high = Camera.PITCH_MAX - Random.int(0, Walker.FIDGET_PITCH)
	local target = camera_target(tiles, from, to, at)
	local facing = Camera.yaw_degrees()
	local bearing = if target and (target.x ~= at.x or target.y ~= at.y)
		then math.deg(math.atan2(target.x - at.x, target.y - at.y))
		else nil
	local off = if bearing and facing then math.abs((bearing - facing + 180) % 360 - 180) else 0
	if target == nil or bearing == nil or off < (if force then 0 else Walker.STEER_MIN_DEGREES) then
		if low then
			debug(`raising the camera from pitch {pitch} to {high}`)
			return if async then Camera.set_pitch_async(high) else Camera.set_pitch(high)
		end
		return false
	end
	local noise = Walker.STEER_NOISE_DEGREES
	local degrees = bearing + Random.int(-noise, noise + 1)
	debug(
		`aiming the camera at {math.round(target.x)}, {math.round(target.y)}: {math.floor(degrees % 360)} deg, {math.round(
			off
		)} deg off`
	)
	if low then
		local yaw = Camera.degrees_to_yaw(degrees)
		return if async then Camera.set_angles_async(yaw, high) else Camera.set_angles(yaw, high)
	end
	return if async then Camera.set_yaw_degrees_async(degrees) else Camera.set_yaw_degrees(degrees)
end

Walker.STEER_CHECK_MS = 1200
Walker.FIDGET_CHANCE = 0.75
Walker.FIDGET_CHANCE_DROP = 0.15
Walker.FIDGET_DELAY_MIN_MS = 300
Walker.FIDGET_DELAY_MAX_MS = 2000
Walker.FIDGET_NEXT_MIN_MS = 100
Walker.FIDGET_NEXT_MAX_MS = 200
Walker.FIDGET_MIN_LEFT_MS = 1500
Walker.FIDGET_PITCH = 250
Walker.FIDGET_ZOOM_NOTCHES = { 1, 2, 4, 2, 1 }

local zoom_home: number? = nil
local zoom_left: number? = nil

local function home_zoom(): number?
	local current = Camera.zoom()
	if
		current
		and (zoom_home == nil or zoom_left == nil or math.abs(current - zoom_left :: number) > Camera.zoom_tolerance)
	then
		zoom_home, zoom_left = current, nil
	end
	return zoom_home
end

local function fidget(zoom: number?)
	local Tasks = lazy("@volcren/antiban_tasks")
	local Antiban = lazy("@volcren/antiban")
	local roll = math.random(1, 4)
	if roll == 1 then
		Tasks.tiny_camera_rotation()
	elseif roll == 2 then
		local pitch = Camera.pitch()
		local target = Random.int(Camera.PITCH_MAX - Walker.FIDGET_PITCH, Camera.PITCH_MAX)
		if pitch and math.abs(target - pitch) > Camera.tolerance and Antiban.task_on("tiny_pitch_change") then
			debug(`tiny pitch change: {pitch} -> {target}`)
			Camera.set_pitch_async(target)
		end
	elseif roll == 3 then
		local current = Camera.zoom()
		if current and zoom and Antiban.task_on("tiny_zoom_change") then
			local range = Antiban.zoom_range()
			local min, max = math.max(Camera.zoom_min(), range.min), math.min(Camera.ZOOM_MAX, range.max)
			local change = (Random.weighted_index(Walker.FIDGET_ZOOM_NOTCHES) or 1)
				* Camera.ZOOM_STEP
				* (if Random.chance(0.5) then 1 else -1)
			local target = math.clamp(zoom + change, min, max)
			if math.abs(target - current) < Camera.ZOOM_STEP / 2 then
				target = math.clamp(zoom - change, min, max)
			end
			if math.abs(target - current) >= Camera.ZOOM_STEP / 2 then
				debug(`tiny zoom change: {current} -> {target}`)
				zoom_left = target
				Camera.set_zoom_async(target)
			end
		end
	else
		Tasks.small_random_mouse()
	end
end

local function shorter(tiles: { NavTile }, from: number, at: number, shown: (NavTile) -> boolean): number
	for i = math.max(from, at - math.random(1, Walker.SHORTER_MAX)), at - 1 do
		if shown(tiles[i]) then
			return i
		end
	end
	return at
end

local function crosses_npc(blocks: { NavTile }, from: Tile, to: NavTile): boolean
	local route = scene_route({ x = from.x, y = from.y }, { x = to.x, y = to.y })
	if route == nil then
		return false
	end
	local function blocked(x: number, y: number): boolean
		for _, b in ipairs(blocks) do
			if b.x == x and b.y == y and b.plane == to.plane then
				return true
			end
		end
		return false
	end
	local tiles = route.tiles
	for i = 2, #tiles do
		local a, b = tiles[i - 1], tiles[i]
		if blocked(b.x, b.y) or (a.x ~= b.x and a.y ~= b.y and (blocked(b.x, a.y) or blocked(a.x, b.y))) then
			return true
		end
	end
	return false
end

local function steps_on(avoided: { NavTile }, from: Tile, to: NavTile): boolean
	local route = scene_route({ x = from.x, y = from.y }, { x = to.x, y = to.y })
	for i, step in ipairs(if route then route.tiles else {}) do
		for _, tile in ipairs(if i > 1 then avoided else {}) do
			if tile.x == step.x and tile.y == step.y and tile.plane == to.plane then
				return true
			end
		end
	end
	return false
end

local function farthest_shown(tiles: { NavTile }, from: number, to: number, shown: (NavTile) -> boolean): number?
	for i = to, from, -1 do
		if shown(tiles[i]) then
			return i
		end
	end
	return nil
end

local function project_quads(tiles: { NavTile }, here: NavTile): { [number]: Geometry.Quad }
	local quads: { [number]: Geometry.Quad } = {}
	local base = Projection.base()
	if base == nil then
		return quads
	end
	local wanted: { number } = {}
	local points: { Host.FinePoint } = {}
	for i, t in ipairs(tiles) do
		if t.plane == here.plane and Walker.distance(t, here) <= Walker.SCREEN_REACH and in_scene(t, base :: Tile) then
			local x, y = (t.x - base.x) * Projection.TILE, (t.y - base.y) * Projection.TILE
			local on = { x = t.x - base.x, y = t.y - base.y }
			table.insert(wanted, i)
			table.insert(points, { x = x, y = y, z = 0, tile = on })
			table.insert(points, { x = x, y = y + Projection.TILE, z = 0, tile = on })
			table.insert(points, { x = x + Projection.TILE, y = y + Projection.TILE, z = 0, tile = on })
			table.insert(points, { x = x + Projection.TILE, y = y, z = 0, tile = on })
		end
	end
	local screen = if #points > 0 then Projection.points(points) else nil
	for n, i in ipairs(wanted) do
		local corners = (screen or {}) :: { [number]: Geometry.Point? }
		local a, b, c, d = corners[n * 4 - 3], corners[n * 4 - 2], corners[n * 4 - 1], corners[n * 4]
		if a and b and c and d then
			quads[i] = Geometry.Quad.new(a, b, c, d)
		end
	end
	return quads
end

local function behind_ground(
	tiles: { NavTile },
	quads: { [number]: Geometry.Quad },
	here: NavTile
): { [number]: boolean }
	local hidden: { [number]: boolean } = {}
	local camera, base = game_state().camera, Projection.base()
	if camera == nil or base == nil then
		return hidden
	end
	local between: { NavTile } = {}
	local index: { [string]: number } = {}
	local in_front: { [number]: { number } } = {}
	for n in quads do
		local t = tiles[n]
		local x, y = tile_centre(t, base.x, base.y)
		local dx, dy = camera.x - x, camera.y - y
		local steps = math.ceil(math.max(math.abs(dx), math.abs(dy)) * 2 / Projection.TILE)
		local front: { number } = {}
		for step = 1, steps do
			local at: NavTile = {
				x = base.x + (x + dx * step / steps) // Projection.TILE,
				y = base.y + (y + dy * step / steps) // Projection.TILE,
				plane = t.plane,
			}
			if at.x ~= t.x or at.y ~= t.y then
				local key = `{at.x},{at.y}`
				if index[key] == nil then
					table.insert(between, at)
					index[key] = #between
				end
				table.insert(front, index[key])
			end
		end
		in_front[n] = front
	end
	local covers = project_quads(between, here)
	for n, quad in quads do
		local centre = Geometry.Quad.mean(quad)
		for _, i in ipairs(in_front[n]) do
			local cover = covers[i]
			if cover and Geometry.Quad.contains(cover, centre) then
				hidden[n] = true
				break
			end
		end
	end
	return hidden
end

type Nearby = { tile: NavTile, along: number }

local function beside_path(tiles: { NavTile }, from: number, to: number): ({ NavTile }, { number })
	local taken: { [string]: boolean } = {}
	for _, t in ipairs(tiles) do
		taken[`{t.x},{t.y},{t.plane}`] = true
	end
	local found: { NavTile } = {}
	local along: { number } = {}
	for i = to, from, -1 do
		local t = tiles[i]
		for dx = -1, 1 do
			for dy = -1, 1 do
				local key = `{t.x + dx},{t.y + dy},{t.plane}`
				if not taken[key] then
					taken[key] = true
					table.insert(found, { x = t.x + dx, y = t.y + dy, plane = t.plane })
					table.insert(along, i)
				end
			end
		end
	end
	return found, along
end

function Walker.here(): NavTile?
	local p = game_state().position
	if p == nil or p.plane == nil then
		return nil
	end
	return { x = p.x, y = p.y, plane = p.plane :: number }
end

local function door(id: number, x: number, y: number): NavLoc
	return { id = id, x = x, y = y, plane = 0, kind = 0, size_x = 1, size_y = 1, option = "Open" }
end

local quest_avoid: { [string]: { NavLoc } } = {
	["Recipe for Disaster"] = {
		door(12348, 3207, 3217),
		door(12349, 3213, 3221),
		door(12350, 3213, 3222),
	},
}
Walker.QUEST_AVOID = quest_avoid

local function with_quest_avoids(options: Host.NavOptions?): Host.NavOptions
	local nav: Host.NavOptions = if options then table.clone(options) else {}
	local avoid: { NavLoc } = table.clone(nav.avoid or {})
	local Quests = lazy("@volcren/quests")
	for quest, locs in Walker.QUEST_AVOID do
		if Quests.state(quest) == "started" then
			table.move(locs, 1, #locs, #avoid + 1, avoid)
		end
	end
	nav.avoid = avoid
	return nav
end

function Walker.plan(to: Tile, plane: number?, options: Host.NavOptions?): NavPlan?
	local here = Walker.here()
	if here == nil then
		return nil
	end
	local plan, err = nav_plan(here, { x = to.x, y = to.y, plane = plane or here.plane }, with_quest_avoids(options))
	if plan == nil then
		Log.log("Walker", `no plan to {to.x}, {to.y}: {err}`)
	end
	return plan
end

function Walker.guard_on(plan: NavPlan): (number?, string?)
	local Transports = lazy("@volcren/transports")
	local inside = #plan.tiles > 0 and Transports.locked_guard_at(plan.tiles[1])
	if inside then
		return 1, inside
	end
	for i = 1, #plan.tiles - 1 do
		local menu = Transports.locked_guard(plan.tiles[i], plan.tiles[i + 1])
		if menu then
			return i, menu
		end
	end
	return nil, nil
end

function Walker.plain_walk(to: Tile, near: number?): boolean
	local Transports = lazy("@volcren/transports")
	local plan = Walker.plan(to, nil, {
		near = near,
		allow_climbs = Transports.allowed_climbs(),
		shortcut_saving = Transports.SHORTCUT_MIN_SAVING_TILES,
	})
	return plan ~= nil and plan.reached and #plan.actions == 0 and Walker.guard_on(plan) == nil
end

Walker.SCENE_LOAD_MS = 10000
Walker.SCENE_LOAD_POLL_MS = 100
Walker.TIMEOUT_MS = 90000

export type WalkOptions = {
	near: number?,
	timeout_ms: number?,
	on_step: ((Tile) -> boolean?)?,
	straight: boolean?,
	randomize: boolean?,
	before_click: ((target: Tile, here: Tile, step: { Tile }) -> boolean?)?,
	after_click: ((target: Tile, here: Tile, step: { Tile }) -> ())?,
	accept: ((entry: Host.MenuEntry) -> boolean)?,
	plane: number?,
	doors: boolean?,
	climbs: boolean?,
	shortcuts: boolean?,
	nav: Host.NavOptions?,
	run: boolean?,
	transports: (boolean | { exclude: { [string]: boolean }?, min_saving_ticks: number? })?,
	prefer_house: boolean?,
	wilderness: boolean?,
}

Walker.RUN_ABOVE_ENERGY = 30
Walker.RUN_RETRY_MS = 20000
Walker.ACTION_RANGE = 16
Walker.PREFER_HOUSE = false
Walker.ACTION_CHECK_MS = 150
Walker.UNDERGROUND = 6400
Walker.ACTION_ATTEMPTS = 3
Walker.SHORTCUT_LANDED_NEAR = 1
Walker.ACTION_IDLE_MS = 1800
Walker.ACTION_TIMEOUT_MS = 15000
Walker.DOOR_CHECK_MS = 200
Walker.DOOR_REOPEN_MS = 3000
Walker.DOOR_STUCK = "seems to be stuck"

local run_retry_at = 0

local function keep_running()
	if Player.is_running() or (Player.run_energy() or 0) <= Walker.RUN_ABOVE_ENERGY or time() < run_retry_at then
		return
	end
	if not Minimap.set_run(true) then
		run_retry_at = time() + Walker.RUN_RETRY_MS
	end
end

local function last_chat(): number
	local all = Host.chat_messages()
	return if all and #all > 0 then all[#all].uid else -1
end

local function door_stuck(since: number): boolean
	for _, m in ipairs(Host.chat_messages() or {}) do
		if m.uid > since and string.find(string.lower(m.text), Walker.DOOR_STUCK, 1, true) then
			return true
		end
	end
	return false
end
Walker.OFF_PATH = 3
Walker.REPLAN_MS = 6000
Walker.CLICK_AHEAD_MIN_MS = 600
Walker.CLICK_AHEAD_MAX_MS = 1500
Walker.FLAG_NEAR = 2
Walker.STUCK_CLICKS = 6
Walker.CLICK_GRACE_MS = 300
Walker.SETTLE_MS = 250
Walker.FLAG_STALE_MS = 1800
Walker.SETTLE_TILES = 2
Walker.MINIMAP_TILES = 20

Walker.CLIMB_PAUSE_MIN_MS = 0
Walker.CLIMB_PAUSE_MAX_MS = 900
Walker.SHORTCUT_PAUSE_MS = 1200

Walker.CAMERA_SETTLE_MS = 600

local function camera_settle()
	local began = time()
	local z, pitch = math.huge, math.huge
	while time() - began < Walker.CAMERA_SETTLE_MS do
		local c = game_state().camera
		if c == nil or (math.abs(c.z - z) <= 2 and math.abs(c.pitch - pitch) <= 2) then
			break
		end
		z, pitch = c.z, c.pitch
		sleep(40)
	end
	debug(`camera settled in {math.floor(time() - began)} ms`)
end

local function same_door(a: NavLoc, b: NavLoc, along: Tile?): boolean
	local dx, dy = b.x - a.x, b.y - a.y
	return a.plane == b.plane
		and a.option == b.option
		and math.max(math.abs(dx), math.abs(dy)) <= 1
		and (along == nil or dx * along.y - dy * along.x == 0)
end

local function wall_along(loc: Host.Loc, across: Tile): Tile?
	if loc.shape == 0 and loc.rotation then
		return if (loc.rotation :: number) % 2 == 0 then { x = 0, y = 1 } else { x = 1, y = 0 }
	end
	if across.x ~= 0 and across.y == 0 then
		return { x = 0, y = 1 }
	elseif across.y ~= 0 and across.x == 0 then
		return { x = 1, y = 0 }
	end
	return nil
end

local function loc_key(l: NavLoc): string
	return `{l.id}@{l.x},{l.y},{l.plane}`
end

local function live_loc(target: NavLoc): Host.Loc?
	for _, loc in ipairs(Host.locs(target.plane, { ids = { target.id } }) or {}) do
		if loc.x == target.x and loc.y == target.y then
			return loc
		end
	end
	return nil
end

type Using = {
	action: NavAction,
	along: Tile?,
	chat: number,
	clicked_at: number,
	from: NavTile,
	still_since: number?,
	checked_at: number,
	start: NavTile,
	landing: NavTile?,
}

local function stuck_state(aimed: Tile?): string
	local function at(t: { x: number, y: number }?): string
		return if t then `{t.x}, {t.y}` else "none"
	end
	local last = Minimenu.clicked()
	local click = "none"
	if last then
		local label = string.gsub(`{last.entry.option} {last.entry.target}`, "<[^>]+>", "")
		click = `"{label}" on {at(last.entry)} with the mouse at {at(last)}`
	end
	local open: { string } = {}
	for _, interface in ipairs(Toplevel.interfaces() or {}) do
		table.insert(open, tostring(interface.group))
	end
	local target = Player.attacking()
	local parts = {
		`aimed at {at(aimed)}`,
		`last click {click}`,
		`mouse now at {at(Mouse.position())}`,
		`walk flag {at(Player.destination())}`,
		`menu open {Minimenu.is_open()}`,
		`interfaces {if #open > 0 then table.concat(open, ", ") else "none"}`,
		`animation {Player.animation() or "unknown"}`,
		`attacking {if target then target.name else "nothing"}`,
		`attacked {Player.is_attacked()}`,
	}
	return `state when stuck: {table.concat(parts, "; ")}`
end

local function walk_plan(to: Tile, opts: WalkOptions): boolean
	local Objects = lazy("@volcren/objects")
	local Clickbox = lazy("@volcren/clickbox")
	local start = Walker.here()
	if start == nil then
		return false
	end
	local near = opts.near or 2
	local goal: NavTile = { x = to.x, y = to.y, plane = opts.plane or start.plane }
	local timeout = opts.timeout_ms or Walker.TIMEOUT_MS
	local randomize = opts.randomize ~= false and not opts.straight
	local nav = with_quest_avoids(opts.nav)
	nav.near = near
	nav.seed = if randomize then math.random(1, 1000000000) else nil
	if opts.doors == false then
		nav.door_options = {}
	end
	if opts.climbs == false then
		nav.climbs = false
	else
		local Transports = lazy("@volcren/transports")
		if nav.allow_climbs == nil then
			nav.allow_climbs = Transports.allowed_climbs({ shortcuts = opts.shortcuts })
		end
		if nav.shortcut_saving == nil then
			nav.shortcut_saving = Transports.SHORTCUT_MIN_SAVING_TILES
		end
	end
	local avoid = nav.avoid :: { NavLoc }
	local failures: { [string]: number } = {}

	local plan: NavPlan? = nil
	local planned_at, planned_base = 0, ""
	local progress = 1
	local action: NavAction? = nil
	local action_loc: Host.Loc? = nil
	local guard_at: number? = nil
	local guard: string? = nil
	local looked_at = 0
	local using: Using? = nil
	local opened: Using? = nil
	local opened_at = 0
	local clicked_at: NavTile? = nil
	local clicked_tile_at: Tile = start
	local clicked_ms = 0
	local moved_ms: number? = nil
	local last_spot = ""
	local still_clicks = 0
	local planned_from: NavTile = start
	local misses = 0
	local ahead_ms = math.random(Walker.CLICK_AHEAD_MIN_MS, Walker.CLICK_AHEAD_MAX_MS)
	local steered_at = 0
	local fidget_at: number? = nil
	local fidget_chance = 0
	local zoom = home_zoom()
	local started = time()
	local resume_at = 0

	local function live_flag(): Tile?
		local flag = Player.destination()
		if flag and moved_ms and time() - math.max(moved_ms :: number, clicked_ms) >= Walker.FLAG_STALE_MS then
			return nil
		end
		return flag
	end

	local function make_plan(drawn: NavTile): boolean
		local began = time()
		local server = server_tile()
		local here = if server and (server.plane == nil or server.plane == drawn.plane)
			then { x = server.x, y = server.y, plane = drawn.plane }
			else drawn
		planned_from = here
		if opts.straight then
			local tiles: { NavTile } = {}
			for _, t in ipairs(line(here, to)) do
				table.insert(tiles, { x = t.x, y = t.y, plane = here.plane })
			end
			plan = { tiles = tiles, actions = {}, reached = true, goal = goal, npc_blocks = {}, avoided = {} }
		else
			local made, err = nav_plan(here, goal, nav)
			local deadline = time() + Walker.SCENE_LOAD_MS
			while made == nil and err == "not logged in" and time() < deadline do
				sleep(Walker.SCENE_LOAD_POLL_MS)
				made, err = nav_plan(here, goal, nav)
			end
			plan = made
			if made == nil then
				Log.log("Walker", `no plan to {to.x}, {to.y} on plane {goal.plane}: {err}`)
				return false
			end
		end
		local made = time()
		local earned = planned_at == 0 or (moved_ms ~= nil and moved_ms > planned_at)
		planned_at, planned_base, progress = made, scene_base(), 1
		if opts.timeout_ms == nil and earned then
			timeout = math.max(timeout, made - started + #(plan :: NavPlan).tiles * Walker.WALK_MS_PER_TILE)
		end
		action = (plan :: NavPlan).actions[1]
		action_loc = if action then live_loc(action.loc) else nil
		guard_at, guard = Walker.guard_on(plan :: NavPlan)
		if guard_at and action and action.at < guard_at then
			guard_at, guard = nil, nil
		end
		debug(
			`planned {#(plan :: NavPlan).tiles} tiles, {#(plan :: NavPlan).actions} actions in {math.floor(made - began)} ms (+{math.floor(
				time() - made
			)} ms loc)`
		)
		return true
	end

	local function stretch_end(p: NavPlan): number
		return guard_at or (if action then action.at else #p.tiles)
	end

	local function give_up(here: NavTile, p: NavPlan, why: string)
		local server = server_tile()
		local server_at = if server then `{server.x}, {server.y}` else "unknown"
		local last = p.tiles[#p.tiles]
		local ends = if last then `{last.x}, {last.y}` else "nowhere"
		local reaches = if p.reached then "reaches the goal" else "doesn't reach the goal"
		local from = `{planned_from.x}, {planned_from.y}`
		Log.log(
			"Walker",
			`couldn't get closer to {to.x}, {to.y} than {Walker.distance(here, to)} tiles: {why}; drawn at {here.x}, {here.y}, server at {server_at}; the plan from {from} has {#p.tiles} tiles and {#p.actions} actions, {reaches} and ends at {ends}`
		)
		local read, state = pcall(stuck_state, if clicked_at then clicked_tile_at else nil)
		Log.log("Walker", if read then state else `couldn't read the state when stuck: {state}`)
	end

	local function failed(a: NavAction, why: string)
		local key = loc_key(a.loc)
		failures[key] = (failures[key] or 0) + 1
		Log.log("Walker", `{a.loc.option} on {key} {why} ({failures[key]} of {Walker.ACTION_ATTEMPTS})`)
		if failures[key] >= Walker.ACTION_ATTEMPTS then
			table.insert(avoid, a.loc)
		end
		using, plan = nil, nil
	end

	local function check_using(here: NavTile)
		local u = using :: Using
		local now = time()
		if u.action.kind == "climb" then
			local to_landing = if u.landing then Walker.distance(here, u.landing :: NavTile) else math.huge
			local landed = u.landing ~= nil
				and here.plane == (u.landing :: NavTile).plane
				and to_landing <= Walker.SHORTCUT_LANDED_NEAR
				and to_landing < Walker.distance(here, u.start)
			if
				landed
				or here.plane ~= u.from.plane
				or (here.y >= Walker.UNDERGROUND) ~= (u.from.y >= Walker.UNDERGROUND)
			then
				debug(
					`climbed to {here.x}, {here.y} on plane {here.plane} {math.floor(now - u.clicked_at)} ms after the click`
				)
				using, plan = nil, nil
				local kept = here.plane == u.from.plane
					and (here.y >= Walker.UNDERGROUND) == (u.from.y >= Walker.UNDERGROUND)
				resume_at = now
					+ (
						if kept
							then Walker.SHORTCUT_PAUSE_MS
							else Random.int(Walker.CLIMB_PAUSE_MIN_MS, Walker.CLIMB_PAUSE_MAX_MS)
					)
				camera_settle()
				return
			end
		elseif now - u.checked_at >= Walker.DOOR_CHECK_MS then
			u.checked_at = now
			if door_stuck(u.chat) then
				failures[loc_key(u.action.loc)] = Walker.ACTION_ATTEMPTS - 1
				failed(u.action, "is stuck")
				return
			end
			if make_plan(here) then
				local next_action = (plan :: NavPlan).actions[1]
				local server = movement()
				local led = server ~= nil and server.moving and Player.destination() == nil
				if (next_action == nil or not same_door(next_action.loc, u.action.loc, u.along)) and not led then
					debug(`door open {math.floor(now - u.clicked_at)} ms after the click`)
					using, opened, opened_at = nil, u, now
					return
				end
			end
		end
		local server = movement()
		local moving = live_flag() ~= nil
			or here.x ~= u.from.x
			or here.y ~= u.from.y
			or (server ~= nil and server.moving)
			or (Player.animation() or -1) ~= -1
		u.from = { x = here.x, y = here.y, plane = u.from.plane }
		if moving then
			u.still_since = nil
		elseif u.still_since == nil then
			u.still_since = now
		end
		if u.still_since and now - (u.still_since :: number) >= Walker.ACTION_IDLE_MS then
			failed(u.action, "did nothing")
		elseif now - u.clicked_at >= Walker.ACTION_TIMEOUT_MS then
			failed(u.action, "timed out")
		end
	end

	local function use(here: NavTile, a: NavAction, loc: Host.Loc, seen: boolean): boolean
		if opts.before_click and opts.before_click({ x = loc.x, y = loc.y }, here, {}) == false then
			return false
		end
		local began = time()
		local chat = last_chat()
		local way = (plan :: NavPlan).tiles
		local wear_for_climb = lazy("@volcren/transports").wear_for_climb
		if a.kind == "climb" and not wear_for_climb(way[a.at], way[math.min(a.at + 1, #way)], a.loc.option) then
			return false
		end
		local buy_for_climb = lazy("@volcren/transports").buy_for_climb
		if a.kind == "climb" and not buy_for_climb(way[a.at], way[math.min(a.at + 1, #way)], a.loc.option) then
			return false
		end
		if a.kind == "climb" and not lazy("@volcren/transports").return_falcon() then
			return false
		end
		if not Objects.interact(loc, a.loc.option, false, not seen) then
			debug(`{a.loc.option} on {loc_key(a.loc)} not clicked ({math.floor(time() - began)} ms)`)
			return false
		end
		debug(`{a.loc.option} on {loc_key(a.loc)} clicked in {math.floor(time() - began)} ms`)
		local tiles = (plan :: NavPlan).tiles
		local before, after = tiles[a.at], tiles[math.min(a.at + 1, #tiles)]
		local along = wall_along(loc, { x = after.x - before.x, y = after.y - before.y })
		local stays = a.kind == "climb"
			and after.plane == before.plane
			and (after.y >= Walker.UNDERGROUND) == (before.y >= Walker.UNDERGROUND)
		using = {
			action = a,
			along = along,
			chat = chat,
			clicked_at = time(),
			from = here,
			checked_at = time(),
			start = before,
			landing = if stays then after else nil,
		}
		return true
	end

	local function in_view(here: NavTile, loc: Host.Loc): boolean
		if Objects.distance(loc, here) > Walker.ACTION_RANGE then
			return false
		end
		local box = Objects.clickbox(loc)
		return box ~= nil and Clickbox.target(box, loc.name or tostring(loc.id)) ~= nil
	end

	while true do
		local position = game_state().position
		if position == nil or position.plane == nil then
			return false
		end
		local here: NavTile = { x = position.x, y = position.y, plane = position.plane :: number }
		Walker.show_route()
		show_camera()
		local spot = `{position.local_x},{position.local_y},{here.plane}`
		if spot ~= last_spot then
			last_spot, moved_ms = spot, time()
		end
		if here.plane == goal.plane and Walker.distance(here, to) <= near then
			return true
		end
		if opts.on_step and opts.on_step({ x = here.x, y = here.y }) == false then
			Log.log("Walker", "stopped")
			return false
		end
		if time() - started > timeout then
			Log.log("Walker", `didn't reach {to.x}, {to.y} on plane {goal.plane} within {timeout} ms`)
			return false
		end
		if scene_base() ~= planned_base and plan ~= nil then
			sleep(Walker.SCENE_SETTLE_MS)
			plan = nil
		end

		if using then
			check_using(here)
		elseif plan == nil or time() - planned_at > Walker.REPLAN_MS then
			if not make_plan(here) then
				return false
			end
		end

		local pause = math.floor(resume_at - time())
		if using == nil and plan ~= nil and pause > 0 then
			debug(`pausing {pause} ms after the climb`)
			sleep(pause)
		end

		local current = plan
		if using == nil and current then
			local p: NavPlan = current
			local last = stretch_end(p)
			local best = math.huge
			for i = progress, last do
				local t = p.tiles[i]
				local d = if t.plane == here.plane then Walker.distance(t, here) else math.huge
				if d < best then
					best, progress = d, i
				end
			end
			local flag = live_flag()
			if best > Walker.OFF_PATH and flag == nil then
				plan = nil
			elseif guard_at then
				if Walker.distance(here, p.tiles[last]) <= 1 and flag == nil then
					if not lazy("@volcren/transports").talk_to_guard(guard :: string) then
						Log.log("Walker", `{guard} didn't let you through to {to.x}, {to.y}`)
						return false
					end
					plan = nil
				end
			elseif action and action_loc then
				local a, loc = action :: NavAction, action_loc :: Host.Loc
				local at_stretch_end = Walker.distance(here, p.tiles[last]) <= 1 and flag == nil
				local reopening = opened ~= nil
					and time() - opened_at < Walker.DOOR_REOPEN_MS
					and same_door(a.loc, (opened :: Using).action.loc, (opened :: Using).along)
				if reopening then
					if time() - looked_at >= Walker.ACTION_CHECK_MS then
						looked_at = time()
						debug("waiting for the door that just opened")
					end
				elseif at_stretch_end or time() - looked_at >= Walker.ACTION_CHECK_MS then
					looked_at = time()
					local seen = in_view(here, loc)
					if at_stretch_end or seen then
						if use(here, a, loc, seen) then
							still_clicks = 0
						elseif at_stretch_end then
							failed(a, "couldn't be clicked")
						end
					end
				end
			elseif action then
				if time() - looked_at >= Walker.ACTION_CHECK_MS then
					looked_at = time()
					action_loc = live_loc((action :: NavAction).loc)
				end
			end
		end

		local walking = plan
		if using == nil and walking then
			local p: NavPlan = walking
			local last = stretch_end(p)
			camera_aim = if DebugDraw.on() then camera_target(p.tiles, progress + 1, last, here) else nil
			local flag = live_flag()
			local flag_at: number? = nil
			if flag then
				local nearest = Walker.FLAG_NEAR + 1
				for i = last, progress, -1 do
					local d = Walker.distance(p.tiles[i], flag :: Tile)
					if d < nearest then
						nearest, flag_at = d, i
						if d == 0 then
							break
						end
					end
				end
			end
			local server = server_tile()
			local lead = if server and server.plane == here.plane then Walker.distance(here, server :: Tile) else 0
			local per_tile = ms_per_tile()
			local left = if flag_at
				then math.max(0, flag_at - progress - lead) * per_tile
				elseif flag then math.max(0, Walker.distance(here, flag :: Tile) - lead) * per_tile
				else 0
			local moving = moved_ms ~= nil and time() - moved_ms < Walker.SETTLE_MS
			local arriving = flag == nil
				and moving
				and clicked_at ~= nil
				and Walker.distance(if server then server :: Tile else here, clicked_tile_at) <= 2
			local need = (flag == nil and not arriving and time() - clicked_ms >= Walker.CLICK_GRACE_MS)
				or (flag ~= nil and left <= ahead_ms and flag_at ~= last)
			if need and flag == nil and clicked_at and clicked_at.x == here.x and clicked_at.y == here.y then
				still_clicks += 1
				if still_clicks >= Walker.STUCK_CLICKS then
					give_up(here, p, `{still_clicks} clicks didn't move the player`)
					return false
				end
				if still_clicks % 2 == 0 then
					plan = nil
					need = false
				end
			end
			if need and plan and last <= progress and flag == nil and Walker.distance(here, p.tiles[last]) == 0 then
				if p.goal.x ~= goal.x or p.goal.y ~= goal.y or p.goal.plane ~= goal.plane then
					plan = nil
				elseif action == nil then
					give_up(here, p, "the plan ends where the player stands")
					return false
				end
				need = false
			end
			if not need and flag and opts.run ~= false and not Mouse.busy() then
				keep_running()
			end
			if not need and flag and not Mouse.busy() then
				local now = time()
				if fidget_at and now >= (fidget_at :: number) and left - ahead_ms >= Walker.FIDGET_MIN_LEFT_MS then
					local made = Biometrics.random_boolean(fidget_chance)
					debug(`tiny move roll at {math.round(fidget_chance * 100)}%: {if made then "made" else "missed"}`)
					if made then
						fidget(zoom)
						steered_at = now
					end
					fidget_chance -= Walker.FIDGET_CHANCE_DROP
					fidget_at = if fidget_chance > 0.001
						then now + Random.int(Walker.FIDGET_NEXT_MIN_MS, Walker.FIDGET_NEXT_MAX_MS)
						else nil
				elseif
					flag_at
					and (flag_at :: number) < last
					and now - steered_at >= Walker.STEER_CHECK_MS
					and left - ahead_ms >= Walker.FIDGET_MIN_LEFT_MS
				then
					steered_at = now
					steer(p.tiles, progress + 1, last, here, false, true)
				end
			end
			if need and plan then
				local from = math.max(progress + 1, (flag_at or 0) + 1)
				local view, blockers = walk_view(), Toplevel.blockers()
				local shown_at: { [number]: boolean } = {}
				local shown_without_windows: { [number]: boolean } = {}
				local function look()
					shown_at, shown_without_windows = {}, {}
					local panels = Toplevel.panel_blockers()
					local stretch = table.move(p.tiles, from, last, 1, {} :: { NavTile })
					local quads = project_quads(stretch, here)
					local hidden = behind_ground(stretch, quads, here)
					for n, quad in quads do
						shown_at[from + n - 1] = not hidden[n] and quad_on_screen(quad, view, blockers)
						shown_without_windows[from + n - 1] = not hidden[n] and quad_on_screen(quad, view, panels)
					end
				end
				local origin: Tile = if server and server.plane == here.plane then server :: Tile else here
				local function clear(t: NavTile): boolean
					return (#p.npc_blocks == 0 or not crosses_npc(p.npc_blocks, origin, t))
						and (#p.avoided == 0 or not steps_on(p.avoided, origin, t))
				end
				local function clickable(t: NavTile): boolean
					for i = from, last do
						if p.tiles[i] == t then
							return shown_at[i] == true and clear(t)
						end
					end
					return false
				end
				local function on_map(t: NavTile): boolean
					local base = Projection.base()
					return t.plane == here.plane
						and Walker.distance(t, here) <= Walker.MINIMAP_TILES
						and base ~= nil
						and in_scene(t, base :: Tile)
						and Walker.on_minimap(t)
						and clear(t)
				end
				local function reaches(t: NavTile, along: number): boolean
					local route = scene_route({ x = origin.x, y = origin.y }, { x = t.x, y = t.y })
					return route ~= nil
						and route.reached
						and #route.tiles - 1 <= math.max(along - progress, 0) + Walker.NEARBY_DETOUR
				end
				local function nearby(): { Nearby }
					local tiles, along = beside_path(p.tiles, from, last)
					local quads = project_quads(tiles, here)
					local hidden = behind_ground(tiles, quads, here)
					local found: { Nearby } = {}
					for n, t in ipairs(tiles) do
						if #found >= Walker.MINIMAP_AFTER - misses then
							break
						end
						local quad = quads[n]
						if
							quad
							and not hidden[n]
							and quad_on_screen(quad, view, blockers)
							and not (moving and Walker.distance(t, here) <= Walker.SETTLE_TILES)
							and reaches(t, along[n])
							and clear(t)
						then
							table.insert(found, { tile = t, along = along[n] })
						end
					end
					return found
				end
				local function ahead(t: Tile): Nearby?
					local tile: NavTile = { x = t.x, y = t.y, plane = here.plane }
					if moving and Walker.distance(tile, here) <= Walker.SETTLE_TILES then
						return nil
					end
					for i = last, from, -1 do
						local on = p.tiles[i]
						if on.x == tile.x and on.y == tile.y and on.plane == tile.plane then
							return if clear(on) then { tile = on, along = i } else nil
						end
					end
					local tiles, along = beside_path(p.tiles, from, last)
					for n, b in ipairs(tiles) do
						if b.x == tile.x and b.y == tile.y and b.plane == tile.plane then
							return if reaches(b, along[n]) and clear(b) then { tile = b, along = along[n] } else nil
						end
					end
					return nil
				end
				local function click(tile: NavTile, along: number, menu: boolean?): Nearby?
					local judged: { [string]: Nearby } = {}
					local function takes(t: Tile): boolean
						local found = ahead(t)
						if found then
							judged[`{t.x},{t.y}`] = found
						end
						return found ~= nil
					end
					local ok, _, redirected = click_projected(tile, opts.accept, menu, nil, nil, takes)
					if not ok then
						return nil
					end
					return if redirected
						then judged[`{redirected.x},{redirected.y}`]
						else { tile = tile, along = along }
				end
				local function pick(): number?
					look()
					local screen = farthest_shown(p.tiles, from, last, clickable)
					if screen == nil and Toplevel.has_interface() then
						local hidden = false
						for i = from, last do
							hidden = hidden or (shown_without_windows[i] == true and not shown_at[i])
						end
						if hidden then
							Log.log("Walker", `closing the {Toplevel.interface_name() or "window"} that hides the way`)
							if Toplevel.escape_clear() then
								blockers = Toplevel.blockers()
								look()
								screen = farthest_shown(p.tiles, from, last, clickable)
							end
						end
					end
					if screen and screen < last and randomize and Biometrics.random_boolean(Walker.SHORTER_CHANCE) then
						screen = shorter(p.tiles, from, screen, clickable)
					end
					return screen
				end
				local began = time()
				if flag == nil then
					steered_at = time()
					steer(p.tiles, progress + 1, last, here, false)
				end
				local on_screen = pick()
				local settling = on_screen ~= nil
					and moving
					and Walker.distance(p.tiles[on_screen :: number], here) <= Walker.SETTLE_TILES
				local beside: { Nearby } = if on_screen == nil then nearby() else {}
				local map: number? = nil
				if on_screen == nil and #beside == 0 then
					if misses >= Walker.MINIMAP_AFTER then
						map = farthest_shown(p.tiles, from, last, on_map)
					end
					if map == nil then
						misses += 1
						debug(`nothing on the way to click, turning the camera (miss {misses})`)
						if not steer(p.tiles, progress + 1, last, here, true) then
							turn_a_little()
						end
					end
				end
				local target: NavTile? = if settling
					then nil
					elseif on_screen then p.tiles[on_screen :: number]
					elseif beside[1] then beside[1].tile
					elseif map then p.tiles[map :: number]
					else nil
				if target then
					local aimed = target :: NavTile
					local step = if opts.before_click or opts.after_click then click_step(aimed, here) else {}
					if opts.before_click and opts.before_click({ x = aimed.x, y = aimed.y }, here, step) == false then
						Log.log("Walker", "stopped")
						return false
					end
					local landed: NavTile? = nil
					local along = last
					if on_screen then
						local tried = on_screen :: number
						for attempt = 1, Walker.SCREEN_FALLBACKS + 1 do
							local nearer = farthest_shown(p.tiles, from, tried - 1, clickable)
							local menu = nearer == nil or attempt == Walker.SCREEN_FALLBACKS + 1
							local hit = click(p.tiles[tried], tried, menu)
							if hit then
								landed, along = hit.tile, hit.along
								break
							end
							if nearer == nil then
								break
							end
							tried = nearer :: number
						end
						if landed == nil then
							beside = nearby()
						end
					end
					local tries = 0
					for _, c in ipairs(beside) do
						if landed ~= nil or misses >= Walker.MINIMAP_AFTER then
							break
						end
						tries += 1
						local hit = click(c.tile, c.along, misses + 1 >= Walker.MINIMAP_AFTER)
						if hit then
							debug(`clicked {hit.tile.x}, {hit.tile.y} beside the path`)
							landed, along = hit.tile, hit.along
						else
							misses += 1
						end
					end
					if landed == nil and map == nil then
						if tries == 0 then
							misses += 1
						end
						if misses >= Walker.MINIMAP_AFTER then
							map = farthest_shown(p.tiles, from, last, on_map)
						end
						if map == nil then
							turn_a_little()
						end
					end
					if landed == nil and map then
						Log.log("Walker", `nothing on screen took the click after {misses} tries, using the minimap`)
						if Walker.click_minimap(p.tiles[map :: number]) then
							landed, along = p.tiles[map :: number], map :: number
						end
					end
					local done = landed or aimed
					debug(
						`{if landed then "clicked" else "didn't click"} {done.x}, {done.y} in {math.floor(
							time() - began
						)} ms, {if flag then "flag left " .. math.floor(left) .. " ms" else "no flag"}`
					)
					if landed then
						local at = landed :: NavTile
						misses = 0
						ahead_ms = math.random(Walker.CLICK_AHEAD_MIN_MS, Walker.CLICK_AHEAD_MAX_MS)
						if not (clicked_at and clicked_at.x == here.x and clicked_at.y == here.y) then
							still_clicks = 0
						end
						clicked_at, clicked_ms, clicked_tile_at = here, time(), at
						table.insert(steps, at)
						if opts.after_click then
							opts.after_click(
								{ x = at.x, y = at.y },
								here,
								if at == aimed then step else click_step(at, here)
							)
						end
						steered_at = time()
						fidget_chance = Walker.FIDGET_CHANCE
						fidget_at = time() + Random.int(Walker.FIDGET_DELAY_MIN_MS, Walker.FIDGET_DELAY_MAX_MS)
						if along < last then
							steer(p.tiles, progress + 1, last, here, on_screen == nil)
						else
							Camera.face(at, on_screen == nil)
						end
					end
				end
			end
		end
		sleep(50)
	end
end

local function wilderness_limit_below(level: number): number?
	for _, limit in ipairs(Walker.WILDERNESS_TELEPORT_LEVELS) do
		if level > limit then
			return limit
		end
	end
	return nil
end

local function refuse_wilderness(to: Tile, opts: WalkOptions)
	local Transports = lazy("@volcren/transports")
	local allowed = if opts.wilderness ~= nil then opts.wilderness else Transports.WILDERNESS
	local here = Walker.here()
	if allowed or here == nil then
		return
	end
	if Transports.wilderness_level(here.x, here.y) == 0 and Transports.wilderness_level(to.x, to.y) > 0 then
		error(
			`won't walk from {here.x}, {here.y} into the Wilderness at {to.x}, {to.y}: Wilderness walks are off (options.wilderness, Transports.WILDERNESS)`
		)
	end
end

local function climb_for(goal: NavTile): boolean
	local here = Walker.here()
	if here == nil or here.plane == goal.plane then
		return false
	end
	if goal.plane > here.plane and Walker.distance(here, goal) > Walker.CLIMB_UP_RANGE then
		return false
	end
	return Walker.climb_toward(goal.plane)
end

local function walk(to: Tile, options: WalkOptions?): boolean
	local opts: WalkOptions = options or {}
	if opts.transports == false or opts.straight then
		refuse_wilderness(to, opts)
		return walk_plan(to, opts)
	end
	if opts.plane == nil then
		local start = Walker.here()
		if start ~= nil then
			opts = table.clone(opts)
			opts.plane = start.plane
		end
	end
	local Transports = lazy("@volcren/transports")
	local choices: { [string]: any } = if type(opts.transports) == "table"
		then table.clone(opts.transports) :: { [string]: any }
		else {}
	choices.shortcuts = opts.shortcuts
	if opts.wilderness ~= nil then
		choices.wilderness = opts.wilderness
	end
	choices.on_step = opts.on_step
	choices.prefer_house = if opts.prefer_house ~= nil then opts.prefer_house else Walker.PREFER_HOUSE
	local hops, failures = 0, 0
	local arrived = false
	repeat
		while hops < Walker.TRANSPORT_HOPS do
			local here = Walker.here()
			if here == nil then
				break
			end
			local goal = { x = to.x, y = to.y, plane = opts.plane or here.plane }
			local used, failed, random = Transports.travel(here, goal, choices :: any)
			if used then
				hops += if random then 0 else 1
			elseif failed then
				failures += 1
				if failures >= Walker.TRANSPORT_FAILURES then
					break
				end
			else
				break
			end
		end
		refuse_wilderness(to, opts)
		local here = Walker.here()
		if here ~= nil then
			local goal = { x = to.x, y = to.y, plane = opts.plane or here.plane }
			if not Transports.walkable(here, goal, choices :: any) and not climb_for(goal) then
				error(
					`no way from {here.x}, {here.y} (plane {here.plane}) to {goal.x}, {goal.y} (plane {goal.plane}): it can't be walked, and no transport that can be used leads there`
				)
			end
		end
		local limit = if here then wilderness_limit_below(Transports.wilderness_level(here.x, here.y)) else nil
		local crossed = false
		local walk_opts = opts
		if limit ~= nil and hops < Walker.TRANSPORT_HOPS then
			local caller_step = opts.on_step
			walk_opts = table.clone(opts)
			walk_opts.on_step = function(tile: Tile): boolean?
				if Transports.wilderness_level(tile.x, tile.y) <= limit then
					crossed = true
					Log.log("Walker", `down to level {limit} Wilderness, looking for a transport again`)
					return false
				end
				return if caller_step then caller_step(tile) else nil
			end
		end
		arrived = walk_plan(to, walk_opts)
	until not crossed
	for _ = 1, Walker.CLIMB_TRIES do
		local now = Walker.here()
		local plane = opts.plane or (now and now.plane)
		if now == nil or plane == nil or not climb_for({ x = to.x, y = to.y, plane = plane }) then
			break
		end
		arrived = walk_plan(to, opts)
	end
	return arrived
end

Walker.TRANSPORT_HOPS = 6
Walker.WILDERNESS_TELEPORT_LEVELS = { 30, 20 }
Walker.TRANSPORT_FAILURES = 4
Walker.CLIMB_REACH = 10
Walker.CLIMB_UP_RANGE = 32
Walker.CLIMB_TRIES = 2
Walker.CLIMB_TIMEOUT_MS = 6000

function Walker.climb_toward(plane: number): boolean
	local here = Walker.here()
	if here == nil or here.plane == plane then
		return false
	end
	local option = if plane < here.plane then "Climb-down" else "Climb-up"
	local Objects = lazy("@volcren/objects")
	local near: { Host.Loc } = {}
	local found: { Host.Loc } = Objects.find() or {}
	for _, loc in ipairs(found) do
		if loc.plane == here.plane and Objects.distance(loc, here) <= Walker.CLIMB_REACH then
			table.insert(near, loc)
		end
	end
	local ids: { number } = {}
	for i, loc in near do
		ids[i] = loc.id
	end
	local views = if #ids > 0 then Host.loc_shown(ids) else nil
	local function spelled(action: string): string
		return string.lower((string.gsub(action, "[%s%-]+", " ")))
	end
	local wanted = spelled(option)
	local best: Host.Loc? = nil
	local best_option = option
	local best_distance = math.huge
	for i, loc in near do
		local view = views and views[i]
		local distance = Objects.distance(loc, here)
		if view and distance < best_distance then
			for _, action in ipairs(view.actions) do
				if spelled(action) == wanted then
					best, best_option, best_distance = loc, action, distance
					break
				end
			end
		end
	end
	if best == nil then
		Log.log(
			"Walker",
			`on plane {here.plane}, wanting plane {plane}: no "{option}" within {Walker.CLIMB_REACH} tiles`
		)
		return false
	end
	Log.log(
		"Walker",
		`on plane {here.plane}, wanting plane {plane}: {best_option} on the {best.name} at {best.x}, {best.y}`
	)
	if not Objects.interact(best, best_option) then
		return false
	end
	local started = Host.time()
	while Host.time() - started < Walker.CLIMB_TIMEOUT_MS do
		local now = Walker.here()
		if now and now.plane ~= here.plane then
			return true
		end
		Host.sleep(100)
	end
	return false
end

function Walker.walk(to: Tile, options: WalkOptions?): boolean
	hide_camera()
	local Tasks = lazy("@volcren/antiban_tasks")
	Tasks.apply_zoom_range()
	Tasks.apply_pitch_range()
	local reached = walk(to, options)
	Walker.hide_route()
	hide_camera()
	return reached
end

return Walker
