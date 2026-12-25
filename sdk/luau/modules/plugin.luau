--!strict

export type Font = "small" | "normal" | "bold"

export type LabelOptions = {
	color: number?,
	font: Font?,
	centered: boolean?,
}

export type Item = {
	id: number,
	count: number,
	name: string,
	color: number?,
}

export type Setting = boolean | number | string

export type Panel = {
	label: (self: Panel, text: string, options: LabelOptions?) -> (),
	header: (self: Panel, text: string) -> (),
	value: (self: Panel, label: string, value: string | number) -> (),
	gap: (self: Panel, height: number) -> (),
	checkbox: (self: Panel, label: string, checked: boolean, change: (checked: boolean) -> ()) -> (),
	button: (self: Panel, text: string, press: () -> ()) -> (),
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
	tabs: (self: Panel, names: { string }, selected: number, change: (selected: number) -> ()) -> (),
	item: (self: Panel, item: Item, text: string) -> (),
	grid: (self: Panel, items: { Item }, pick: (index: number) -> ()) -> (),
}

export type Definition = {
	title: string?,
	draw: (panel: Panel) -> (),
	update: (() -> ())?,
}

type Field = {
	id: string?,
	kind: string,
	label: string?,
	default: any,
	options: { string }?,
	min: number?,
	max: number?,
}

type Handler = (value: number) -> ()

export type Plugin = {
	render: () -> ({ any }, { [number]: Handler }),
	update: (() -> ())?,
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
	return {
		id = whole(item.id),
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

	function panel:button(text, press)
		add({ button = { text = tostring(text) } }, function()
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
		add({ slider = { name = tostring(name), min = whole(min), max = whole(max), value = whole(value) } }, change)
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

	return panel, items, handlers
end

function Plugin.new(definition: Definition): Plugin
	local page = 1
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
	}
end

return Plugin
