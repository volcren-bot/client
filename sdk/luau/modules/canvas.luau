--!strict
local Draw = require("@volcren/draw")
local Geometry = require("@volcren/geometry")
local Host = require("@volcren/host")
local Projection = require("@volcren/projection")
type Tile = Projection.Tile
type Point = Geometry.Point
type Color = Draw.Color
type Area = Host.Area
export type Spot = { x: number, y: number }

export type Canvas = {
	shapes: { Host.DebugShape },
	outline: (self: Canvas, tiles: { Tile }, color: Color, width: number?) -> (),
	line: (self: Canvas, from: Spot, to: Spot, color: Color, width: number?) -> (),
	label: (self: Canvas, at: Spot, text: string, color: Color, bold: boolean?) -> (),
	loc: (self: Canvas, loc: Host.Loc, faces: Color?, hull: Color?) -> (),
	screen_line: (self: Canvas, from: Point, to: Point, color: Color, width: number?) -> (),
	screen_polygon: (self: Canvas, points: { Point }, color: Color, width: number?) -> (),
	screen_fill: (self: Canvas, points: { Point }, color: Color) -> (),
	screen_box: (self: Canvas, area: Area, color: Color, width: number?) -> (),
	screen_circle: (self: Canvas, center: Point, radius: number, color: Color) -> (),
	screen_arrow: (self: Canvas, from: Point, to: Point, color: Color) -> (),
	screen_label: (self: Canvas, at: Point, text: string, color: Color, bold: boolean?, centered: boolean?) -> (),
}

local Canvas = {
	CIRCLE_CORNERS = 20,
	ARROW_SHAFT = 0.16,
	ARROW_HEAD = 0.4,
	ARROW_HEAD_LENGTH = 0.55,
}

local TILE = Projection.TILE

local function ground(spot: Spot): Host.FinePoint
	local x, y = math.round(spot.x * TILE + TILE / 2), math.round(spot.y * TILE + TILE / 2)
	return { x = x, y = y, tile = { x = x // TILE, y = y // TILE } }
end

local function key(x: number, y: number): string
	return `{x},{y}`
end

function Canvas.new(): Canvas
	local shapes: { Host.DebugShape } = {}
	local canvas = { shapes = shapes } :: Canvas

	local function path(points: { Host.FinePoint }, color: Color, width: number?)
		local shape: Host.DebugShape = {
			kind = "path",
			points = points,
			r = color.r,
			g = color.g,
			b = color.b,
			a = color.a,
			width = math.round(width or 1),
		}
		table.insert(shapes, shape)
	end

	local function screen_path(points: { Point }, color: Color, width: number?, closed: boolean)
		local shape: Host.DebugShape = {
			kind = "screen_path",
			points = points,
			r = color.r,
			g = color.g,
			b = color.b,
			a = color.a,
			width = math.round(width or 1),
			closed = closed,
		}
		table.insert(shapes, shape)
	end

	function canvas:outline(tiles, color, width)
		local inside: { [string]: boolean } = {}
		for _, t in ipairs(tiles) do
			inside[key(t.x, t.y)] = true
		end
		for _, t in ipairs(tiles) do
			local tile = { x = t.x, y = t.y }
			local function corner(dx: number, dy: number): Host.FinePoint
				return { x = (t.x + dx) * TILE, y = (t.y + dy) * TILE, tile = tile }
			end
			local sw, nw, ne, se = corner(0, 0), corner(0, 1), corner(1, 1), corner(1, 0)
			if not inside[key(t.x - 1, t.y)] then
				path({ sw, nw }, color, width)
			end
			if not inside[key(t.x, t.y + 1)] then
				path({ nw, ne }, color, width)
			end
			if not inside[key(t.x + 1, t.y)] then
				path({ ne, se }, color, width)
			end
			if not inside[key(t.x, t.y - 1)] then
				path({ se, sw }, color, width)
			end
		end
	end

	function canvas:line(from, to, color, width)
		path({ ground(from), ground(to) }, color, width)
	end

	function canvas:label(at, text, color, bold)
		local shape: Host.DebugShape = {
			kind = "label",
			at = ground(at),
			text = text,
			r = color.r,
			g = color.g,
			b = color.b,
			a = color.a,
			bold = bold,
		}
		table.insert(shapes, shape)
	end

	function canvas:loc(loc, faces, hull)
		local shape: Host.DebugShape = {
			kind = "loc",
			loc_kind = loc.kind,
			x = loc.x,
			y = loc.y,
			id = loc.id,
			faces = faces,
			hull = hull,
		}
		table.insert(shapes, shape)
	end

	function canvas:screen_line(from, to, color, width)
		screen_path({ from, to }, color, width, false)
	end

	function canvas:screen_polygon(points, color, width)
		screen_path(points, color, width, true)
	end

	function canvas:screen_fill(points, color)
		local shape: Host.DebugShape =
			{ kind = "screen_fill", points = points, r = color.r, g = color.g, b = color.b, a = color.a }
		table.insert(shapes, shape)
	end

	function canvas:screen_box(area, color, width)
		local right, bottom = area.x + area.width, area.y + area.height
		canvas:screen_polygon({
			{ x = area.x, y = area.y },
			{ x = right, y = area.y },
			{ x = right, y = bottom },
			{ x = area.x, y = bottom },
		}, color, width)
	end

	function canvas:screen_circle(center, radius, color)
		local points: { Point } = {}
		for corner = 1, Canvas.CIRCLE_CORNERS do
			local angle = corner / Canvas.CIRCLE_CORNERS * 2 * math.pi
			table.insert(points, { x = center.x + math.cos(angle) * radius, y = center.y + math.sin(angle) * radius })
		end
		canvas:screen_fill(points, color)
	end

	function canvas:screen_arrow(from, to, color)
		local dx, dy = to.x - from.x, to.y - from.y
		local function at(along: number, aside: number): Point
			return { x = from.x + dx * along - dy * aside, y = from.y + dy * along + dx * aside }
		end
		local neck = 1 - Canvas.ARROW_HEAD_LENGTH
		local shaft, head = Canvas.ARROW_SHAFT, Canvas.ARROW_HEAD
		canvas:screen_fill({ at(0, -shaft), at(neck, -shaft), at(neck, shaft), at(0, shaft) }, color)
		canvas:screen_fill({ at(neck, -head), at(1, 0), at(neck, head) }, color)
		canvas:screen_polygon({
			at(0, -shaft),
			at(neck, -shaft),
			at(neck, -head),
			at(1, 0),
			at(neck, head),
			at(neck, shaft),
			at(0, shaft),
		}, Draw.BLACK, 2)
	end

	function canvas:screen_label(at, text, color, bold, centered)
		local shape: Host.DebugShape = {
			kind = "screen_label",
			x = math.round(at.x),
			y = math.round(at.y),
			text = text,
			r = color.r,
			g = color.g,
			b = color.b,
			a = color.a,
			bold = bold,
			centered = centered,
		}
		table.insert(shapes, shape)
	end

	return canvas
end

return Canvas
