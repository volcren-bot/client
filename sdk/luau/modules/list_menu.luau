--!strict
local Host = require("@volcren/host")
type Widget = Host.Widget
local Biometrics = require("@volcren/biometrics")
local Chat = require("@volcren/chat")
local Keyboard = require("@volcren/keyboard")
local Log = require("@volcren/log")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")

export type List = {
	group: number,
	title: number,
	title_index: number,
	list: number,
	close: number,
	close_index: number?,
}

export type Destination = {
	key: string,
	name: string,
	available: boolean,
	row: Widget,
}

export type Menu = {
	is_open: () -> boolean,
	destinations: () -> { Destination }?,
	names: (available_only: boolean?) -> { string }?,
	find: (name: string) -> Destination?,
	close_button: () -> Widget?,
	close: (key_probability: number?) -> boolean,
}

export type Choice = {
	tag: string,
	key_chance: number,
	key_probability: number?,
	timeout_ms: number,
}

local ListMenu = {}

ListMenu.LISTS = {
	{ group = 187, title = 0, title_index = 1, list = 3, close = 4 },
	{ group = 947, title = 3, title_index = 3, list = 9, close = 3, close_index = 4 },
} :: { List }
ListMenu.LOCKED_COLOUR = "5f5f5f"
ListMenu.POLL_MS = 50

function ListMenu.new(titled: ((title: string) -> boolean)?, cancel: string?): Menu
	local function shows(list: List): boolean
		local wanted = titled
		if wanted == nil then
			return true
		end
		local title = Widgets.child(list.group, list.title, list.title_index)
		return title ~= nil and wanted(title.text or "")
	end

	local function open_list(): List?
		for _, list in ipairs(ListMenu.LISTS) do
			if Toplevel.is_open(list.group) and shows(list) then
				return list
			end
		end
		return nil
	end

	local function is_open(): boolean
		return open_list() ~= nil
	end

	local function destinations(): { Destination }?
		local list = open_list()
		local rows = if list then Host.widget_children(list.group, list.list) else nil
		if rows == nil then
			return nil
		end
		local found: { Destination } = {}
		for _, row in ipairs(rows) do
			if row.kind == Widgets.TEXT and not row.hidden and row.text ~= nil then
				local key, name = string.match(Chat.clean(row.text), "^(%w+):%s*(.+)$")
				if key ~= nil and name ~= nil and name ~= cancel then
					local locked = string.find(row.text, `<col={ListMenu.LOCKED_COLOUR}>`, 1, true) ~= nil
					table.insert(found, { key = key, name = name, available = not locked, row = row })
				end
			end
		end
		table.sort(found, function(a: Destination, b: Destination)
			return a.row.y < b.row.y
		end)
		return found
	end

	local function names(available_only: boolean?): { string }?
		local all = destinations()
		if all == nil then
			return nil
		end
		local listed: { string } = {}
		for _, d in ipairs(all) do
			if d.available or not available_only then
				table.insert(listed, d.name)
			end
		end
		return listed
	end

	local function find(name: string): Destination?
		return Widgets.find_by_name(destinations() or {}, name, function(d: Destination): string?
			return d.name
		end)
	end

	local function close_button(): Widget?
		local list = open_list()
		if list == nil then
			return nil
		end
		if list.close_index == nil then
			local button = Host.widget(list.group, list.close)
			return if button ~= nil and not button.hidden then button else nil
		end
		return Widgets.shown_child(list.group, list.close, list.close_index)
	end

	local function close(key_probability: number?): boolean
		local list = open_list()
		if list == nil then
			return true
		end
		return Toplevel.close(list.group, close_button, Toplevel.escape_chance(key_probability))
	end

	return {
		is_open = is_open,
		destinations = destinations,
		names = names,
		find = find,
		close_button = close_button,
		close = close,
	}
end

function ListMenu.key_code(d: Destination): number?
	return if string.match(d.key, "^%w$") then string.byte(string.upper(d.key)) else nil
end

function ListMenu.click(menu: Menu, d: Destination, timeout_ms: number): boolean
	Mouse.click(d.row)
	return Widgets.wait_gone(menu.is_open, timeout_ms, ListMenu.POLL_MS)
end

function ListMenu.select(menu: Menu, name: string, choice: Choice): string?
	local d = menu.find(name)
	if d == nil then
		return nil
	end
	if not d.available then
		Log.log(choice.tag, `{d.name} isn't unlocked`)
		return nil
	end
	local given = choice.key_probability
	local probability = if given ~= nil and given > 0 then given else Biometrics.random_double(choice.key_chance)
	local code = ListMenu.key_code(d)
	if code ~= nil and Random.chance(probability) then
		Keyboard.key_press(code)
		if Widgets.wait_gone(menu.is_open, choice.timeout_ms, ListMenu.POLL_MS) then
			return "key"
		end
		Log.log(choice.tag, `key {d.key} to {d.name} left the list open`)
		if not menu.is_open() then
			return "key"
		end
		local refreshed = menu.find(name)
		if refreshed == nil then
			return nil
		end
		d = refreshed
	end
	if ListMenu.click(menu, d, choice.timeout_ms) then
		return "click"
	end
	Log.log(choice.tag, `clicking {d.name} left the list open`)
	return nil
end

return ListMenu
