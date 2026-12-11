--!strict
local Host = require("@volcren/host")
local game_state = Host.game_state
local sleep = Host.sleep
local sleep_async = Host.sleep_async
local time = Host.time
type CameraState = Host.CameraState
type Tile = Host.Tile
local Geometry = require("@volcren/geometry")
local Keyboard = require("@volcren/keyboard")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")
local Box = Geometry.Box
local Point = Geometry.Point
type Box = Geometry.Box
type Point = Geometry.Point
local Biometrics = require("@volcren/biometrics")
local Log = require("@volcren/log")
local Toplevel = require("@volcren/toplevel")

export type Method = "mouse" | "keys"

local Camera = {}

Camera.TURN = 16384
Camera.PITCH_MIN = 1024
Camera.PITCH_MAX = 3064
Camera.ZOOM_MIN = 128
Camera.BOAT_ZOOM_MIN = -100
Camera.ABOARD_VARBIT = 19104
Camera.ZOOM_MAX = 896
Camera.ZOOM_STEP = 25

Camera.method = "mouse" :: Method
Camera.tolerance = 64
Camera.zoom_tolerance = 12

Camera.DRAG_MS = 120
Camera.DRAG_MS_PER_DEGREE = 4.5
Camera.DRAG_MS_SPREAD = 0.2

Camera.ZOOM_BURST = { 6, 11 }
Camera.ZOOM_NOTCH_MS = { 8, 40 }
Camera.ZOOM_PAUSE_MS = { 400, 1000 }
Camera.ZOOM_SETTLE_MS = { 40, 70 }
Camera.ZOOM_SPIN_NOTCHES = 12
Camera.ZOOM_SPIN_CHANCE = { 0.01, 0.06 }
Camera.ZOOM_SPIN_MS = { 3, 9 }
Camera.ZOOM_SPIN_START_MS = { 15, 25 }
Camera.ZOOM_OVERSHOOT = { 1, 4 }

Camera.FACE_LIMIT = 70
Camera.LOOK_SPREAD = 12
Camera.FACE_PITCH_SLACK = 200
Camera.FACE_CHANCES = { { 2, 0.1 }, { 12, 0.8 }, { 20, 1 } }
Camera.FACE_TASK_CHANCE = 0.05
Camera.face_task = nil :: (() -> ())?
Camera.face_enabled = true

local YAW_PER_PIXEL = 16.4
local PITCH_PER_PIXEL = 15.4

function Camera.state(): CameraState?
	return game_state().camera
end

function Camera.yaw_to_degrees(yaw: number): number
	return (Camera.TURN - yaw) % Camera.TURN * 360 / Camera.TURN
end

function Camera.degrees_to_yaw(degrees: number): number
	return (Camera.TURN - math.round(degrees * Camera.TURN / 360)) % Camera.TURN
end

function Camera.pitch_to_degrees(pitch: number): number
	return pitch * 360 / Camera.TURN
end

function Camera.degrees_to_pitch(degrees: number): number
	return math.round(degrees * Camera.TURN / 360)
end

function Camera.yaw(): number?
	local camera = Camera.state()
	return if camera then camera.yaw else nil
end

function Camera.yaw_degrees(): number?
	local yaw = Camera.yaw()
	return if yaw then Camera.yaw_to_degrees(yaw) else nil
end

function Camera.pitch(): number?
	local camera = Camera.state()
	return if camera then camera.pitch else nil
end

function Camera.pitch_degrees(): number?
	local pitch = Camera.pitch()
	return if pitch then Camera.pitch_to_degrees(pitch) else nil
end

function Camera.zoom_min(): number
	return if Host.varbit(Camera.ABOARD_VARBIT) == 1 then Camera.BOAT_ZOOM_MIN else Camera.ZOOM_MIN
end

function Camera.zoom(): number?
	local camera = Camera.state()
	return if camera then camera.zoom else nil
end

local function yaw_difference(from: number, to: number): number
	local d = (to - from) % Camera.TURN
	return if d > Camera.TURN / 2 then d - Camera.TURN else d
end

local function differences(camera: CameraState, yaw: number?, pitch: number?): (number, number)
	return if yaw then yaw_difference(camera.yaw, yaw) else 0, if pitch then pitch - camera.pitch else 0
end

local function reached(camera: CameraState, yaw: number?, pitch: number?): boolean
	local dyaw, dpitch = differences(camera, yaw, pitch)
	return math.abs(dyaw) <= Camera.tolerance and math.abs(dpitch) <= Camera.tolerance
end

local function clamp_pitch(pitch: number?): number?
	return if pitch then math.clamp(pitch, Camera.PITCH_MIN, Camera.PITCH_MAX) else nil
end

local function settle(): CameraState?
	local last = Camera.state()
	for _ = 1, 40 do
		sleep(Random.int(30, 50))
		local now = Camera.state()
		if now == nil or last == nil then
			return now
		end
		if now.yaw == last.yaw and now.pitch == last.pitch then
			return now
		end
		last = now
	end
	return last
end

local function drag_start(dx: number, dy: number): Point?
	local view = Toplevel.viewport()
	if view == nil then
		return nil
	end
	local margin = 40
	local x1 = math.max(view.x1 + margin, view.x1 + margin - dx)
	local x2 = math.min(view.x2 - margin, view.x2 - margin - dx)
	local y1 = math.max(view.y1 + margin, view.y1 + margin - dy)
	local y2 = math.min(view.y2 - margin, view.y2 - margin - dy)
	if x1 > x2 or y1 > y2 then
		return nil
	end
	local room = Box.new(x1, y1, x2, y2)
	local blockers = Toplevel.blockers() or {}
	local function fits(p: Point): boolean
		return Toplevel.is_visible(p, view, blockers)
			and Toplevel.is_visible(Point.new(p.x + dx, p.y + dy), view, blockers)
	end
	local here = if Mouse.busy() then nil else Mouse.position()
	if here and Box.contains(room, here) and fits(here) then
		return here
	end
	for _ = 1, 20 do
		local p = Box.random_point_center(room)
		if fits(p) then
			return p
		end
	end
	return nil
end

local function is_mouse_at(p: Point): boolean
	local here = Mouse.position()
	return here ~= nil and here.x == p.x and here.y == p.y
end

local function drag_ms(dyaw: number, dpitch: number): number
	local degrees = math.sqrt(dyaw * dyaw + dpitch * dpitch) * 360 / Camera.TURN
	local spread = Camera.DRAG_MS_SPREAD
	return (Camera.DRAG_MS + Camera.DRAG_MS_PER_DEGREE * degrees) * Random.float(1 - spread, 1 + spread)
end

local function plan_drag(camera: CameraState, yaw: number?, pitch: number?): (Point?, number, number, number)
	local state = game_state()
	local view = Toplevel.viewport()
	if view == nil then
		return nil, 0, 0, 0
	end
	local scale = state.ui_scale or 1
	local dyaw, dpitch = differences(camera, yaw, pitch)
	local dx = -dyaw / YAW_PER_PIXEL * scale
	local dy = dpitch / PITCH_PER_PIXEL * scale
	local limit_x, limit_y = (view.x2 - view.x1) / 2, (view.y2 - view.y1) / 2
	local shrink = math.min(1, limit_x / math.max(math.abs(dx), 1), limit_y / math.max(math.abs(dy), 1))
	dx = math.round(dx * shrink)
	dy = math.round(dy * shrink)
	return drag_start(dx, dy), dx, dy, drag_ms(dyaw * shrink, dpitch * shrink)
end

local function drag(camera: CameraState, yaw: number?, pitch: number?): boolean
	local start, dx, dy, ms = plan_drag(camera, yaw, pitch)
	if start == nil then
		return false
	end
	if not is_mouse_at(start) then
		Mouse.move(start)
	end
	return Mouse.drag(start, Point.new(start.x + dx, start.y + dy), ms, "middle")
end

local function hold_key(yaw: number?, pitch: number?): boolean
	local camera = Camera.state()
	if camera == nil then
		return false
	end
	local dyaw, dpitch = differences(camera, yaw, pitch)
	local keys = Keyboard.keys
	local key: number
	local remaining: (CameraState) -> number
	if math.abs(dyaw) >= math.abs(dpitch) then
		key = if dyaw > 0 then keys.RIGHT else keys.LEFT
		local sign = if dyaw > 0 then 1 else -1
		remaining = function(c: CameraState): number
			return sign * yaw_difference(c.yaw, yaw :: number)
		end
	else
		key = if dpitch > 0 then keys.UP else keys.DOWN
		local sign = if dpitch > 0 then 1 else -1
		remaining = function(c: CameraState): number
			return sign * ((pitch :: number) - c.pitch)
		end
	end

	Keyboard.key_down(key)
	local started = time()
	local last, last_time = remaining(camera), time()
	local speed = 0
	while time() - started < 5000 do
		sleep(Random.int(8, 16))
		local now = Camera.state()
		if now == nil then
			break
		end
		local left, now_time = remaining(now), time()
		if now_time > last_time then
			speed = math.max(speed, (last - left) / (now_time - last_time))
		end
		if left <= Camera.tolerance / 2 + speed * 60 then
			break
		end
		last = left
		last_time = now_time
	end
	Keyboard.key_up(key)
	return true
end

local function turn(yaw: number?, pitch: number?, method: Method?): boolean
	pitch = clamp_pitch(pitch)
	local how = method or Camera.method
	for _ = 1, 6 do
		local camera = settle()
		if camera == nil then
			return false
		end
		if reached(camera, yaw, pitch) then
			return true
		end
		local ok
		if how == "keys" then
			ok = hold_key(yaw, pitch)
		else
			ok = drag(camera, yaw, pitch)
		end
		if not ok then
			return false
		end
		Random.sleep(60, 200)
	end
	local camera = settle()
	if camera and reached(camera, yaw, pitch) then
		return true
	end
	Log.log("Camera", "the camera didn't reach the angle")
	return false
end

function Camera.set_yaw(yaw: number, method: Method?): boolean
	return turn(yaw % Camera.TURN, nil, method)
end

function Camera.set_yaw_degrees(degrees: number, method: Method?): boolean
	return Camera.set_yaw(Camera.degrees_to_yaw(degrees), method)
end

function Camera.set_pitch(pitch: number, method: Method?): boolean
	return turn(nil, pitch, method)
end

function Camera.set_pitch_degrees(degrees: number, method: Method?): boolean
	return Camera.set_pitch(Camera.degrees_to_pitch(degrees), method)
end

function Camera.set_angles(yaw: number, pitch: number, method: Method?): boolean
	return turn(yaw % Camera.TURN, pitch, method)
end

local function turn_async(yaw: number?, pitch: number?): boolean
	pitch = clamp_pitch(pitch)
	local camera = Camera.state()
	if camera == nil then
		return false
	end
	if reached(camera, yaw, pitch) then
		return true
	end
	local start, dx, dy, ms = plan_drag(camera, yaw, pitch)
	if start == nil then
		return false
	end
	if not is_mouse_at(start) then
		Mouse.move_async(start, true)
	end
	Mouse.drag_async(start, Point.new(start.x + dx, start.y + dy), ms, "middle")
	return true
end

function Camera.set_yaw_async(yaw: number): boolean
	return turn_async(yaw % Camera.TURN, nil)
end

function Camera.set_yaw_degrees_async(degrees: number): boolean
	return Camera.set_yaw_async(Camera.degrees_to_yaw(degrees))
end

function Camera.set_pitch_async(pitch: number): boolean
	return turn_async(nil, pitch)
end

function Camera.set_angles_async(yaw: number, pitch: number): boolean
	return turn_async(yaw % Camera.TURN, pitch)
end

local function scroll_spot(): (boolean, Point?)
	local view = Toplevel.viewport()
	if view == nil then
		return false, nil
	end
	local blockers = Toplevel.blockers() or {}
	local here = Mouse.position()
	if here ~= nil and Toplevel.is_visible(here, view, blockers) then
		return true, nil
	end
	local w, h = view.x2 - view.x1, view.y2 - view.y1
	local spot =
		Toplevel.visible_point(Box.new(view.x1 + w * 0.25, view.y1 + h * 0.25, view.x2 - w * 0.25, view.y2 - h * 0.25))
	if spot == nil then
		return false, nil
	end
	return true, Point.random(spot, 30)
end

local function between(range: { number }, lean: number): number
	return Random.mode(range[1] + (range[2] - range[1]) * lean, range[1], range[2])
end

local function zoom_pace(): number
	return Biometrics.get_probability(Biometrics.ZOOM_PACE)
end

local function zoom_spins(notches: number): boolean
	if notches < Camera.ZOOM_SPIN_NOTCHES then
		return false
	end
	local chance = Camera.ZOOM_SPIN_CHANCE
	return Random.chance(chance[1] + (chance[2] - chance[1]) * Biometrics.get_probability(Biometrics.ZOOM_SPIN))
end

local function zoom_burst(): number
	return math.round(between(Camera.ZOOM_BURST, zoom_pace()))
end

local function zoom_pause(): number
	return math.round(between(Camera.ZOOM_PAUSE_MS, 1 - zoom_pace()))
end

local function zoom_notches(target: number, current: number, overshoot: number): number
	local notches = math.max(1, math.round(math.abs(target - current) / Camera.ZOOM_STEP))
	if target == Camera.zoom_min() or target == Camera.ZOOM_MAX then
		return notches + overshoot
	end
	return notches
end

local function queue_notches(count: number, down: boolean, spin: boolean)
	local mean = if spin
		then Random.float(Camera.ZOOM_SPIN_MS[1], Camera.ZOOM_SPIN_MS[2])
		else between(Camera.ZOOM_NOTCH_MS, 1 - zoom_pace())
	for i = 1, count do
		if i > 1 then
			local gap = if spin and i <= 3
				then Random.float(Camera.ZOOM_SPIN_START_MS[1], Camera.ZOOM_SPIN_START_MS[2])
				else mean * Random.float(0.6, 1.4)
			sleep_async(math.max(1, math.round(gap)))
		end
		Mouse.scroll_async(1, down)
	end
end

local function zoom_start(target: number): (number?, boolean)
	local current = Camera.zoom()
	if current == nil then
		return nil, false
	end
	if math.abs(target - current) <= Camera.zoom_tolerance then
		return current, true
	end
	local ok, over = scroll_spot()
	if not ok then
		return nil, false
	end
	if over then
		Mouse.move_async(over)
	end
	return current, false
end

function Camera.set_zoom_async(zoom: number): boolean
	local target = math.clamp(zoom, Camera.zoom_min(), Camera.ZOOM_MAX)
	local current, done = zoom_start(target)
	if current == nil or done then
		return done
	end
	local down = target < current
	local left = zoom_notches(target, current, math.random(Camera.ZOOM_OVERSHOOT[1], Camera.ZOOM_OVERSHOOT[2]))
	if zoom_spins(left) then
		queue_notches(left, down, true)
		return true
	end
	while left > 0 do
		local burst = math.min(left, zoom_burst())
		queue_notches(burst, down, false)
		left -= burst
		if left > 0 then
			sleep_async(zoom_pause())
		end
	end
	return true
end

function Camera.set_zoom(zoom: number): boolean
	local target = math.clamp(zoom, Camera.zoom_min(), Camera.ZOOM_MAX)
	local current, done = zoom_start(target)
	if current == nil or done then
		return done
	end
	local overshoot = math.random(Camera.ZOOM_OVERSHOOT[1], Camera.ZOOM_OVERSHOOT[2])
	local spin = zoom_spins(zoom_notches(target, current, overshoot))
	local stuck = 0
	for _ = 1, 20 do
		if math.abs(target - current) <= Camera.zoom_tolerance then
			return true
		end
		local left = zoom_notches(target, current, overshoot)
		local burst = if spin then left else math.min(left, zoom_burst())
		queue_notches(burst, target < current, spin)
		if not Mouse.wait() then
			return false
		end
		spin = false
		if burst < left then
			sleep(zoom_pause())
		else
			Random.sleep(Camera.ZOOM_SETTLE_MS[1], Camera.ZOOM_SETTLE_MS[2])
		end
		local now = Camera.zoom()
		if now == nil then
			return false
		end
		stuck = if now == current then stuck + 1 else 0
		if stuck >= 2 then
			Log.log("Camera", `the zoom stopped at {now}`)
			return false
		end
		current = now
	end
	Log.log("Camera", "the camera didn't reach the zoom")
	return false
end

function Camera.face_chance(tiles: number): number
	local points = Camera.FACE_CHANCES
	if tiles <= points[1][1] then
		return points[1][2]
	end
	for i = 2, #points do
		local a, b = points[i - 1], points[i]
		if tiles <= b[1] then
			return a[2] + (b[2] - a[2]) * (tiles - a[1]) / (b[1] - a[1])
		end
	end
	return points[#points][2]
end

local function facing_yaw(camera: CameraState, tile: Tile, me: Tile): number?
	local facing = Camera.yaw_to_degrees(camera.yaw)
	local bearing = math.deg(math.atan2(tile.x - me.x, tile.y - me.y))
	local ahead = (bearing - facing + 180) % 360 - 180
	if math.abs(ahead) <= Camera.FACE_LIMIT then
		return nil
	end
	local sign = if ahead < 0 then -1 else 1
	local left_off = Random.right(0, Camera.FACE_LIMIT)
	return Camera.degrees_to_yaw(facing + ahead - sign * left_off)
end

function Camera.look_at(tile: Tile, from: Tile?): boolean
	local me = from or game_state().position
	if me == nil or (tile.x == me.x and tile.y == me.y) then
		return false
	end
	local bearing = math.deg(math.atan2(tile.x - me.x, tile.y - me.y))
	local spread = Camera.LOOK_SPREAD
	return Camera.set_yaw(Camera.degrees_to_yaw(bearing + Random.mean(-spread, spread)))
end

function Camera.face(tile: Tile, force: boolean?, from: Tile?): boolean
	if not Camera.face_enabled then
		return false
	end
	local state = game_state()
	local me, camera = from or state.position, state.camera
	if me == nil or camera == nil then
		return false
	end
	if tile.x == me.x and tile.y == me.y then
		return false
	end
	local yaw = facing_yaw(camera, tile, me)
	if yaw == nil then
		return false
	end
	local chance = Camera.face_chance(math.max(math.abs(tile.x - me.x), math.abs(tile.y - me.y)))
	if not force and chance < 1 and not Biometrics.random_boolean(chance) then
		return false
	end
	local task = Camera.face_task
	if task and Biometrics.random_boolean(Camera.FACE_TASK_CHANCE) then
		local ok = Camera.set_yaw(yaw)
		task()
		return ok
	end
	if camera.pitch < Camera.PITCH_MAX - Camera.FACE_PITCH_SLACK then
		return Camera.set_angles(yaw, Camera.PITCH_MAX)
	end
	return Camera.set_yaw(yaw)
end

return Camera
