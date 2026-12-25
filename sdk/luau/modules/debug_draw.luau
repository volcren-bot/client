--!strict
local Canvas = require("@volcren/canvas")
local Draw = require("@volcren/draw")
local Geometry = require("@volcren/geometry")
local Host = require("@volcren/host")
local Projection = require("@volcren/projection")
type Tile = Projection.Tile
type Point = Geometry.Point
export type Spot = Canvas.Spot

local DebugDraw = {}

local layers: { [string]: () -> () } = {}
local kinds: { [string]: Draw.Layer } = {}
local order: { string } = {}
local recording: Canvas.Canvas? = nil
local screen_shown = false
local world_shown = false

function DebugDraw.on(): boolean
	return Host.script_debugging()
end

function DebugDraw.render()
	local world = Canvas.new()
	local screen: { Host.Shape } = {}
	if DebugDraw.on() then
		for _, name in ipairs(order) do
			recording = world
			local ok, shapes = pcall(Draw.record, layers[name], kinds[name])
			recording = nil
			if not ok then
				error(shapes, 0)
			end
			table.move(shapes, 1, #shapes, #screen + 1, screen)
		end
	end
	if #screen > 0 or screen_shown then
		screen_shown = #screen > 0
		local clear: Host.Shape = { kind = "clear" }
		table.insert(screen, 1, clear)
		Host.draw_batch(screen)
	end
	if #world.shapes > 0 or world_shown then
		world_shown = #world.shapes > 0
		Host.debug_shapes(world.shapes)
	end
end

function DebugDraw.set(name: string, paint: (() -> ())?, layer: Draw.Layer?)
	if paint == nil then
		if layers[name] == nil then
			return
		end
		layers[name] = nil
		kinds[name] = nil
		table.remove(order, table.find(order, name) :: number)
	else
		if layers[name] == nil then
			table.insert(order, name)
		end
		layers[name] = paint
		kinds[name] = layer or "world"
	end
	DebugDraw.render()
end

local function canvas(): Canvas.Canvas
	local into = recording
	if into == nil then
		error("DebugDraw world drawings only work inside a DebugDraw.set paint function")
	end
	return into
end

function DebugDraw.outline(tiles: { Tile }, color: Draw.Color, width: number?)
	canvas():outline(tiles, color, width)
end

function DebugDraw.line(from: Spot, to: Spot, color: Draw.Color, width: number?)
	canvas():line(from, to, color, width)
end

function DebugDraw.label(at: Spot, text: string, color: Draw.Color, bold: boolean?)
	canvas():label(at, text, color, bold)
end

function DebugDraw.screen_label(at: Point, text: string, color: Draw.Color, bold: boolean?)
	canvas():screen_label(at, text, color, bold)
end

function DebugDraw.loc(loc: Host.Loc, faces: Draw.Color?, hull: Draw.Color?)
	canvas():loc(loc, faces, hull)
end

return DebugDraw
