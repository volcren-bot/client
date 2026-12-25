--!strict
local Canvas = require("@volcren/canvas")

export type Font = "small" | "normal" | "bold"

export type ButtonStyle = "normal" | "flat" | "raised"

export type LabelOptions = {
	color: number?,
	font: Font?,
	centered: boolean?,
}

export type Item = {
	id: number?,
	sprite: number?,
	count: number,
	name: string,
	color: number?,
}

export type Column = {
	name: string,
	width: number,
	sorted: boolean?,
}

export type Part = {
	text: string,
	color: number?,
}

export type Row = {
	cells: { string | { Part } },
	selected: boolean?,
}

export type Setting = boolean | number | string

export type Panel = {
	label: (self: Panel, text: string, options: LabelOptions?) -> (),
	header: (self: Panel, text: string) -> (),
	value: (self: Panel, label: string, value: string | number) -> (),
	gap: (self: Panel, height: number) -> (),
	checkbox: (self: Panel, label: string, checked: boolean, change: (checked: boolean) -> ()) -> (),
	button: (self: Panel, text: string, press: () -> (), style: ButtonStyle?) -> (),
	dropdown: (
		self: Panel,
		name: string,
		options: { string },
		selected: number,
		change: (selected: number) -> ()
	) -> (),
	slider: (
		self: Panel,
		name: string,
		min: number,
		max: number,
		value: number,
		change: (value: number) -> ()
	) -> (),
	edit: (self: Panel, name: string, text: string, change: (text: string) -> ()) -> (),
	number: (
		self: Panel,
		name: string,
		min: number,
		max: number,
		value: number,
		change: (value: number) -> ()
	) -> (),
	spinner: (
		self: Panel,
		name: string,
		min: number,
		max: number,
		value: number,
		change: (value: number) -> ()
	) -> (),
	tabs: (self: Panel, names: { string }, selected: number, change: (selected: number) -> ()) -> (),
	item: (self: Panel, item: Item, text: string) -> (),
	grid: (self: Panel, items: { Item }, pick: (index: number) -> ()) -> (),
	table: (
		self: Panel,
		columns: { Column },
		rows: { Row },
		pick: (row: number) -> (),
		sort: (column: number) -> ()
	) -> (),
	box: (self: Panel, title: string, draw: () -> (), height: number?) -> (),
}

export type Definition = {
	title: string?,
	draw: (panel: Panel) -> (),
	update: (() -> ())?,
	interval: number?,
	paint: ((canvas: Canvas.Canvas) -> ())?,
}

export type Request = {
	url: string,
	method: string?,
	headers: { [string]: string }?,
	body: string?,
	timeout: number?,
}

export type Response = {
	ok: boolean,
	status: number,
	headers: { [string]: string },
	body: string,
	data: any,
}

type Done = (response: Response?, problem: string?) -> ()

type Field = {
	id: string?,
	kind: string,
	label: string?,
	default: any,
	options: { string }?,
	min: number?,
	max: number?,
}

type Handler = (value: number, text: string) -> ()

export type Plugin = {
	render: () -> ({ any }, { [number]: Handler }),
	update: (() -> ())?,
	interval: number?,
	paint: (() -> { any })?,
	answer: (number: number, response: Response?, problem: string?) -> (),
}

local g = _G :: any
local fields: { Field } = g.plugin_settings or {}
local values: { [string]: any } = {}
local SETTINGS = "settings"

local Plugin = {}

function Plugin.load(name: string): any
	return g.plugin_load(name)
end

function Plugin.save(name: string, value: any)
	g.plugin_save(name, value)
end

function Plugin.setting(id: string): Setting
	local value = values[id]
	if value == nil then
		error(`the manifest has no setting "{id}"`, 2)
	end
	return value
end

local asked: { [number]: Done } = {}

function Plugin.request(request: Request, done: Done)
	asked[g.plugin_request(request)] = done
end

local function answer(number: number, response: Response?, problem: string?)
	local done = asked[number]
	asked[number] = nil
	if done then
		done(response, problem)
	end
end

function Plugin.hop(world: number): (boolean, string?)
	return g.plugin_hop(world)
end

function Plugin.solve_puzzle(): (boolean, string?)
	return g.plugin_solve_puzzle()
end

function Plugin.is_acting(): boolean
	return g.plugin_acting()
end

function Plugin.stop_acting()
	g.plugin_stop_acting()
end

local function whole(value: number): number
	return math.round(value)
end

local function fits(field: Field, value: any): boolean
	if type(value) ~= type(field.default) then
		return false
	end
	if field.kind == "choice" then
		return table.find(field.options or {}, value) ~= nil
	end
	if field.kind == "number" then
		return value >= (field.min or value) and value <= (field.max or value)
	end
	return true
end

if #fields > 0 then
	local saved = Plugin.load(SETTINGS)
	for _, field in fields do
		if field.id and field.default ~= nil then
			local value = if type(saved) == "table" then saved[field.id] else nil
			values[field.id] = if fits(field, value) then value else field.default
		end
	end
end

local function draw_settings(panel: Panel)
	for _, field in fields do
		local label = field.label or field.id or ""
		local id = field.id
		if field.kind == "label" or id == nil then
			panel:header(label)
			continue
		end
		local function change(value: Setting)
			values[id] = value
			Plugin.save(SETTINGS, values)
		end
		if field.kind == "check" then
			panel:checkbox(label, values[id], change)
			panel:gap(4)
		elseif field.kind == "choice" then
			local options = field.options or {}
			panel:label(label)
			panel:dropdown(label, options, table.find(options, values[id]) or 1, function(at)
				change(options[at])
			end)
		else
			panel:value(label, values[id])
			panel:slider(label, field.min or 0, field.max or 0, values[id], change)
		end
	end
end

local function cell(item: Item): Item
	if item.id == nil and item.sprite == nil then
		error(`"{item.name}" has neither an id nor a sprite`, 3)
	end
	return {
		id = whole(item.id or 0),
		sprite = item.sprite and whole(item.sprite),
		count = math.clamp(whole(item.count), 0, 2147483647),
		name = item.name,
		color = item.color and whole(item.color),
	}
end

local function new_panel(): (Panel, { any }, { [number]: Handler })
	local items: { any } = {}
	local handlers: { [number]: Handler } = {}

	local function add(item: any, handler: Handler?)
		table.insert(items, item)
		if handler then
			handlers[#items] = handler
		end
	end

	local panel = {} :: Panel

	function panel:label(text, options)
		local chosen: LabelOptions = options or {}
		add({
			label = {
				text = tostring(text),
				color = chosen.color and whole(chosen.color),
				font = chosen.font or "normal",
				centered = chosen.centered == true,
			},
		})
	end

	function panel:header(text)
		add({ header = { text = tostring(text) } })
	end

	function panel:value(label, value)
		add({ value = { label = tostring(label), value = tostring(value) } })
	end

	function panel:gap(height)
		add({ gap = { height = whole(height) } })
	end

	function panel:checkbox(label, checked, change)
		add({ checkbox = { label = tostring(label), checked = checked } }, function(value)
			change(value ~= 0)
		end)
	end

	function panel:button(text, press, style)
		add({ button = { text = tostring(text), style = style or "normal" } }, function()
			press()
		end)
	end

	function panel:dropdown(name, options, selected, change)
		add(
			{ dropdown = { name = tostring(name), options = options, selected = math.max(whole(selected) - 1, 0) } },
			function(value)
				change(value + 1)
			end
		)
	end

	function panel:slider(name, min, max, value, change)
		add(
			{ slider = { name = tostring(name), min = whole(min), max = whole(max), value = whole(value) } },
			function(picked)
				change(picked)
			end
		)
	end

	function panel:edit(name, text, change)
		add({ edit = { name = tostring(name), text = tostring(text) } }, function(_, typed)
			change(typed)
		end)
	end

	local function number(
		name: string,
		min: number,
		max: number,
		value: number,
		steps: boolean,
		change: (value: number) -> ()
	)
		add({
			number = {
				name = tostring(name),
				min = whole(min),
				max = whole(max),
				value = whole(value),
				steps = steps,
			},
		}, function(picked)
			change(picked)
		end)
	end

	function panel:number(name, min, max, value, change)
		number(name, min, max, value, false, change)
	end

	function panel:spinner(name, min, max, value, change)
		number(name, min, max, value, true, change)
	end

	function panel:tabs(names, selected, change)
		add({ tabs = { names = names, selected = math.max(whole(selected) - 1, 0) } }, function(value)
			change(value + 1)
		end)
	end

	function panel:item(item, text)
		add({ item = { item = cell(item), text = tostring(text) } })
	end

	function panel:grid(list, pick)
		local cells = {}
		for _, item in list do
			table.insert(cells, cell(item))
		end
		add({ grid = { cells = cells } }, function(value)
			pick(value + 1)
		end)
	end

	function panel:table(columns, rows, pick, sort)
		local wire_columns = {}
		for _, column in columns do
			table.insert(wire_columns, {
				name = column.name,
				width = whole(column.width),
				sorted = column.sorted == true,
			})
		end
		local wire_rows = {}
		for _, row in rows do
			local cells = {}
			for _, cell in row.cells do
				table.insert(cells, if type(cell) == "string" then { { text = cell } } else cell)
			end
			table.insert(wire_rows, { cells = cells, selected = row.selected == true })
		end
		add({ table = { columns = wire_columns, rows = wire_rows } }, function(value)
			if value < 0 then
				sort(-value)
			else
				pick(value + 1)
			end
		end)
	end

	function panel:box(title, draw, height)
		add({ box = { title = tostring(title), height = height and whole(height) } })
		draw()
		add("box_end")
	end

	return panel, items, handlers
end

function Plugin.new(definition: Definition): Plugin
	local page = 1
	local paint = definition.paint
	return {
		render = function()
			local panel, items, handlers = new_panel()
			if #fields > 0 then
				panel:tabs({ definition.title or "Main", "Settings" }, page, function(picked)
					page = picked
				end)
			end
			if page == 2 then
				draw_settings(panel)
			else
				definition.draw(panel)
			end
			return items, handlers
		end,
		update = definition.update,
		interval = definition.interval,
		paint = if paint
			then function()
				local canvas = Canvas.new()
				paint(canvas)
				return canvas.shapes
			end
			else nil,
		answer = answer,
	}
end

return Plugin
