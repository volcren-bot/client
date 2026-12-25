--!strict
local Canvas = require("@volcren/canvas")
local Draw = require("@volcren/draw")
local Host = require("@volcren/host")
local Inventory = require("@volcren/inventory")
local LightBox = require("@volcren/light_box")
local Lights = require("./lights")
local Path = require("./path")
local Plugin = require("@volcren/plugin")
local PuzzleBox = require("@volcren/puzzle_box")
local Widgets = require("@volcren/widgets")

type Point = { x: number, y: number }

local LOOK_MS = 100
local NEAREST = Draw.color(255, 235, 0)
local FARTHEST = Draw.color(255, 60, 0)
local PRESS = Draw.color(30, 230, 70)
local TRY = Draw.color(0, 210, 255)
local DIM = 0x9f9f9f
local GREEN = 0x1ee646
local PROBLEM = 0xff5040

local ARROW_REACH = 0.32
local LARGEST_DOT = 0.24
local SMALLEST_DOT = 0.08
local FRAME = 3
local TEXT_GAP = 6

local path: Path.Path? = nil
local unsolvable = false
local lights: Lights.Lights? = nil
local act_problem: string? = nil

local function watch_puzzle(board: { number }?)
	if board == nil then
		path, unsolvable = nil, false
	elseif path == nil or not Path.follow(path, board) then
		path = Path.new(board)
		unsolvable = path == nil
	end
end

local function hovered_button(): number?
	local connection = Host.connection()
	local x, y = connection and connection.mouse_x, connection and connection.mouse_y
	if x == nil or y == nil then
		return nil
	end
	for button = 1, LightBox.BUTTONS do
		local area = Widgets.get(LightBox.GROUP, LightBox.FIRST_BUTTON + button - 1)
		if area and x >= area.x and y >= area.y and x < area.x + area.width and y < area.y + area.height then
			return button
		end
	end
	return nil
end

local function watch_lights(lit: number?)
	if lit == nil then
		lights = nil
		return
	end
	local seen = lights or Lights.new()
	lights = seen
	Lights.see(seen, Host.time(), lit, hovered_button())
end

local function blend(part: number): Draw.Color
	local function channel(from: number, to: number): number
		return math.round(from + (to - from) * part)
	end
	return Draw.color(channel(NEAREST.r, FARTHEST.r), channel(NEAREST.g, FARTHEST.g), channel(NEAREST.b, FARTHEST.b))
end

local function write_above(canvas: Canvas.Canvas, area: Host.Area, text: string)
	if Plugin.setting("show_left") == true then
		canvas:screen_label({ x = area.x + area.width / 2, y = area.y - TEXT_GAP }, text, Draw.WHITE, true, true)
	end
end

local function paint_puzzle(canvas: Canvas.Canvas, solution: Path.Path)
	local area = Widgets.get(PuzzleBox.GROUP, PuzzleBox.PIECES)
	if area == nil then
		return
	end
	local left = Path.left(solution)
	write_above(canvas, area, if left == 0 then "Solved!" else `Moves left: {left}`)
	if Plugin.setting("show_moves") ~= true then
		return
	end
	local size = area.width / PuzzleBox.SIZE
	local function center(cell: number): Point
		return {
			x = area.x + (cell % PuzzleBox.SIZE + 0.5) * size,
			y = area.y + (cell // PuzzleBox.SIZE + 0.5) * size,
		}
	end
	local count = Plugin.setting("moves") :: number
	local gaps = Path.gaps(solution, count)
	for index = #gaps - 1, 1, -1 do
		local from, to = center(gaps[index]), center(gaps[index + 1])
		local part = if count > 1 then (index - 1) / (count - 1) else 0
		local color = blend(part)
		if Plugin.setting("style") == "Dots" then
			local radius = size * (LARGEST_DOT + (SMALLEST_DOT - LARGEST_DOT) * part)
			canvas:screen_circle(to, radius + 1.5, Draw.BLACK)
			canvas:screen_circle(to, radius, color)
		else
			local dx, dy = (to.x - from.x) * ARROW_REACH, (to.y - from.y) * ARROW_REACH
			canvas:screen_arrow({ x = to.x - dx, y = to.y - dy }, { x = to.x + dx, y = to.y + dy }, color)
		end
	end
end

local function lights_text(seen: Lights.Lights): string
	if seen.lit and LightBox.is_solved(seen.lit) then
		return "Solved!"
	end
	if seen.plan then
		return `Presses left: {#seen.plan}`
	end
	return "Press each blue button once"
end

local function paint_lights(canvas: Canvas.Canvas, seen: Lights.Lights)
	local area = Widgets.get(LightBox.GROUP, LightBox.LIGHTS)
	if area then
		write_above(canvas, area, lights_text(seen))
	end
	if Plugin.setting("show_buttons") ~= true or (seen.lit and LightBox.is_solved(seen.lit)) then
		return
	end
	for _, button in seen.plan or Lights.untried(seen) do
		local target = Widgets.get(LightBox.GROUP, LightBox.FIRST_BUTTON + button - 1)
		if target and not target.hidden then
			local color = if seen.plan then PRESS else TRY
			canvas:screen_box(target, Draw.BLACK, FRAME + 2)
			canvas:screen_box(target, color, FRAME)
		end
	end
end

local function is_open(): boolean
	return path ~= nil or unsolvable or lights ~= nil
end

local function has_puzzle(): boolean
	if is_open() then
		return true
	end
	for _, item in Inventory.items() or {} do
		local name = item.name or ""
		if name == LightBox.ITEM or string.sub(name, 1, #PuzzleBox.ITEM) == PuzzleBox.ITEM then
			return true
		end
	end
	return false
end

local function solve()
	if has_puzzle() then
		local _, why = Plugin.solve_puzzle()
		act_problem = why
	else
		act_problem = "no puzzle to open"
	end
end

local function draw_status(panel: Plugin.Panel)
	if path then
		local left = Path.left(path)
		panel:value("Open", "Puzzle box")
		if left == 0 then
			panel:label("Solved!", { color = GREEN })
		else
			panel:value("Moves left", left)
		end
	elseif unsolvable then
		panel:value("Open", "Puzzle box")
		panel:label("This one can't be solved.", { color = PROBLEM })
	elseif lights then
		panel:value("Open", "Light box")
		panel:value("Buttons learned", `{LightBox.BUTTONS - #Lights.untried(lights)} of {LightBox.BUTTONS}`)
		if lights.plan and not (lights.lit and LightBox.is_solved(lights.lit)) then
			panel:value("Presses left", #lights.plan)
		elseif lights.plan then
			panel:label("Solved!", { color = GREEN })
		else
			panel:label("Press each blue button once, so the", { color = DIM })
			panel:label("plugin learns what it does.", { color = DIM })
		end
	else
		panel:label("Open a puzzle box or a light box to")
		panel:label("see its solution.")
	end
end

return Plugin.new({
	title = "Puzzle",
	interval = LOOK_MS,
	update = function()
		local was_open = is_open()
		watch_puzzle(PuzzleBox.state())
		watch_lights(LightBox.state())
		if is_open() and not was_open then
			act_problem = nil
		end
	end,
	paint = function(canvas)
		if path then
			paint_puzzle(canvas, path)
		elseif lights then
			paint_lights(canvas, lights)
		end
	end,
	draw = function(panel)
		panel:header("Puzzle")
		draw_status(panel)
		panel:gap(6)
		if Plugin.is_acting() then
			panel:button("Stop solving", Plugin.stop_acting)
		else
			panel:button("Solve puzzle", solve)
			if not is_open() then
				panel:label("This opens one from your inventory.", { color = DIM })
			end
		end
		if act_problem then
			panel:label(`Can't solve: {act_problem}.`, { color = PROBLEM })
		end
	end,
})
