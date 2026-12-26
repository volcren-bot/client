--!strict
local Host = require("@volcren/host")
local widget = Host.widget
local widget_children = Host.widget_children
type Widget = Host.Widget
type Loc = Host.Loc
type Npc = Host.Npc
type MenuEntry = Host.MenuEntry
local BankpinKeypad = require("@volcren/bankpin_keypad")
local Biometrics = require("@volcren/biometrics")
local Chat = require("@volcren/chat")
local Geometry = require("@volcren/geometry")
local Interact = require("@volcren/interact")
local Mouse = require("@volcren/mouse")
local Npcs = require("@volcren/npcs")
local Objects = require("@volcren/objects")
local Player = require("@volcren/player")
local Random = require("@volcren/random")
local Sailing = require("@volcren/sailing")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")
local Box = Geometry.Box

export type Mode = "board" | "recover"

local BoatSelection = {}

BoatSelection.GROUP = 934
BoatSelection.FRAME = 2
BoatSelection.TITLE_INDEX = 1
BoatSelection.CLOSE_INDEX = 11
BoatSelection.FRIEND = 8
BoatSelection.LIST = 19
BoatSelection.RECENT = 21
BoatSelection.MODE_VARBIT = 18553
BoatSelection.MODES = table.freeze({ [3] = "board", [5] = "recover" } :: { [number]: Mode })
BoatSelection.LAST_BOAT_VARBIT = Sailing.BOAT_VARBIT
BoatSelection.PORT_VARBIT = 19260
BoatSelection.PORT_VARBIT_STRIDE = Sailing.SLOT_STRIDE
BoatSelection.UNAVAILABLE_COLOR = 0x9f9f9f
BoatSelection.SLOTS = 5
BoatSelection.GANGPLANK = "Gangplank"
BoatSelection.BOARD_OPTION = "Board"
BoatSelection.FRIEND_OPTION = "Board friend's boat"
BoatSelection.FRIEND_QUERY = "Enter name:"
BoatSelection.SHIPWRIGHT_OPTION = "Recover-boat"
BoatSelection.RECOVER_OPTION = "Recover"

BoatSelection.OPEN_TIMEOUT_MS = 8000
BoatSelection.BOARD_TIMEOUT_MS = 6000
BoatSelection.RECOVER_TIMEOUT_MS = 4000
BoatSelection.POLL_MS = 100
BoatSelection.MAX_SCROLLS = 12

export type Boat = {
	slot: number?,
	name: string,
	location: string?,
	recent: boolean,
	available: boolean,
	cost: number?,
	expanded: boolean,
	visible: boolean,
	row: Widget,
	button: Widget,
}

local function owns(child: number): (MenuEntry) -> boolean
	local id = BoatSelection.GROUP * 65536 + child
	return function(entry: MenuEntry): boolean
		return entry.id == id
	end
end

function BoatSelection.mode(): Mode?
	if not Toplevel.is_open(BoatSelection.GROUP) then
		return nil
	end
	local value = Host.varbit(BoatSelection.MODE_VARBIT)
	return if value == nil then nil else BoatSelection.MODES[value]
end

function BoatSelection.is_open(mode: Mode?): boolean
	local open = BoatSelection.mode()
	return open ~= nil and (mode == nil or open == mode)
end

function BoatSelection.wait_open(mode: Mode?, timeout_ms: number?): boolean
	return Widgets.wait_for(function(): boolean
		return BoatSelection.is_open(mode)
	end, timeout_ms or BoatSelection.OPEN_TIMEOUT_MS, BoatSelection.POLL_MS)
end

function BoatSelection.title(): string?
	if not Toplevel.is_open(BoatSelection.GROUP) then
		return nil
	end
	local title = Widgets.shown_child(BoatSelection.GROUP, BoatSelection.FRAME, BoatSelection.TITLE_INDEX)
	return if title and title.text then Chat.clean(title.text) else nil
end

function BoatSelection.port(slot: number): number?
	return (Host.varbit(BoatSelection.PORT_VARBIT + (slot - 1) * BoatSelection.PORT_VARBIT_STRIDE))
end

local function within(w: Widget, view: Widget): boolean
	return w.y >= view.y and w.y + w.height <= view.y + view.height
end

local function other_slots(): { number }
	local last = Host.varbit(BoatSelection.LAST_BOAT_VARBIT)
	local slots: { number } = {}
	for slot = 1, BoatSelection.SLOTS do
		if slot ~= last and (BoatSelection.port(slot) or 0) ~= 0 then
			table.insert(slots, slot)
		end
	end
	return slots
end

local function read(child: number, recent: boolean, out: { Boat })
	local view = widget(BoatSelection.GROUP, child)
	if view == nil or view.hidden then
		return
	end
	local others = if recent then {} else other_slots()
	local rows: { Boat } = {}
	for _, k in ipairs(widget_children(BoatSelection.GROUP, child) or {}) do
		if k.hidden then
			continue
		end
		local boat = rows[#rows]
		if k.kind == Widgets.RECTANGLE and (k.action == "Expand" or k.action == "Collapse") then
			local row: Boat = {
				slot = if recent then Host.varbit(BoatSelection.LAST_BOAT_VARBIT) else nil,
				name = Chat.clean(k.name or ""),
				location = nil,
				recent = recent,
				available = false,
				cost = nil,
				expanded = k.action == "Collapse",
				visible = false,
				row = k,
				button = k,
			}
			table.insert(rows, row)
		elseif boat ~= nil and k.kind == Widgets.TEXT and k.text ~= nil then
			local text = Chat.clean(k.text)
			local slot = string.match(text, "^(%d+) %- ")
			local location = string.match(text, "^Location:%s*(.-)%s*$")
			if k.action == BoatSelection.BOARD_OPTION or k.action == BoatSelection.RECOVER_OPTION then
				boat.button = k
				boat.available = k.text_color ~= BoatSelection.UNAVAILABLE_COLOR
				boat.visible = recent or within(k, view)
				if k.action == BoatSelection.RECOVER_OPTION then
					boat.cost = tonumber((string.gsub(text, ",", "")))
				end
			elseif slot ~= nil and not recent then
				boat.slot = others[tonumber(slot) :: number]
			elseif location ~= nil then
				boat.location = location
			end
		end
	end
	for _, boat in ipairs(rows) do
		if boat.button ~= boat.row then
			table.insert(out, boat)
		end
	end
end

function BoatSelection.boats(): { Boat }?
	if not BoatSelection.is_open() then
		return nil
	end
	local found: { Boat } = {}
	read(BoatSelection.RECENT, true, found)
	read(BoatSelection.LIST, false, found)
	return found
end

function BoatSelection.find(boat: string | number): Boat?
	local all = BoatSelection.boats()
	if all == nil then
		return nil
	end
	if type(boat) == "number" then
		for _, b in ipairs(all) do
			if b.slot == boat then
				return b
			end
		end
		return nil
	end
	return Widgets.find_by_name(all, boat, function(b: Boat): string?
		return b.name
	end)
end

function BoatSelection.recent(): Boat?
	for _, b in ipairs(BoatSelection.boats() or {}) do
		if b.recent then
			return b
		end
	end
	return nil
end

function BoatSelection.scroll_to(boat: string | number): Boat?
	local last: number? = nil
	for _ = 1, BoatSelection.MAX_SCROLLS do
		local b = BoatSelection.find(boat)
		local view = widget(BoatSelection.GROUP, BoatSelection.LIST)
		if b == nil or view == nil then
			return nil
		end
		if b.visible then
			return b
		end
		if last == b.button.y then
			return nil
		end
		last = b.button.y
		Mouse.scroll(Biometrics.random_mode_integer(2, 1, 3), b.button.y > view.y, Box.from_area(view))
		Random.sleep(80, 250)
	end
	return nil
end

local function press(mode: Mode, boat: string | number): (Boat?, string?)
	if not BoatSelection.is_open(mode) then
		return nil, `the {mode} window isn't open`
	end
	local b = BoatSelection.scroll_to(boat)
	if b == nil then
		return nil, `no boat {boat} in the list`
	end
	if not b.available then
		return nil, `{b.name} is moored at {b.location or "another port"}`
	end
	if not Interact.with(b.button, b.button.action or "", owns(b.button.child), false) then
		return nil, `couldn't click {b.button.action} on {b.name}`
	end
	return b, nil
end

local function wait_aboard(): boolean
	return Widgets.wait_for(Sailing.is_aboard, BoatSelection.BOARD_TIMEOUT_MS, BoatSelection.POLL_MS)
end

function BoatSelection.board(boat: (string | number)?): (boolean, string?)
	local wanted = boat
	if wanted == nil then
		local recent = BoatSelection.recent()
		wanted = recent and recent.name
	end
	if wanted == nil then
		return false, "no boat boarded before"
	end
	local b, why = press("board", wanted)
	if b == nil then
		return false, why
	end
	if not wait_aboard() then
		return false, `didn't board {b.name}`
	end
	return true, nil
end

function BoatSelection.board_friend(name: string): (boolean, string?)
	if not BoatSelection.is_open("board") then
		return false, "the board window isn't open"
	end
	local button = widget(BoatSelection.GROUP, BoatSelection.FRIEND)
	if button == nil or button.hidden then
		return false, "the friend's boat button isn't shown"
	end
	if not Interact.with(button, BoatSelection.FRIEND_OPTION, owns(BoatSelection.FRIEND), false) then
		return false, `couldn't click {BoatSelection.FRIEND_OPTION}`
	end
	if not Chat.answer_query(BoatSelection.FRIEND_QUERY, name) then
		return false, "the name prompt didn't show"
	end
	if not wait_aboard() then
		return false, `didn't board {name}'s boat`
	end
	return true, nil
end

function BoatSelection.recover(boat: string | number): (boolean, string?)
	local listed = BoatSelection.find(boat)
	local slot = listed and listed.slot
	local before = if slot then BoatSelection.port(slot) else nil
	if slot == nil or before == nil then
		return false, `no boat {boat} with a known slot in the list`
	end
	local b, why = press("recover", boat)
	if b == nil then
		return false, why
	end
	if
		not Widgets.wait_for(function(): boolean
			local now = BoatSelection.port(slot)
			return now ~= nil and now ~= before
		end, BoatSelection.RECOVER_TIMEOUT_MS, BoatSelection.POLL_MS)
	then
		return false, `{b.name} wasn't recovered`
	end
	return true, nil
end

function BoatSelection.close_button(): Widget?
	return Widgets.shown_child(BoatSelection.GROUP, BoatSelection.FRAME, BoatSelection.CLOSE_INDEX)
end

function BoatSelection.close(key_probability: number?): boolean
	if not Toplevel.is_open(BoatSelection.GROUP) then
		return true
	end
	return Toplevel.close(BoatSelection.GROUP, BoatSelection.close_button, key_probability)
end

function BoatSelection.nearest_gangplank(): Loc?
	local me = Player.position()
	if me == nil then
		return nil
	end
	local near = Objects.find(BoatSelection.GANGPLANK) or {}
	if #near == 0 then
		return nil
	end
	local ids: { number } = {}
	for i, loc in ipairs(near) do
		ids[i] = loc.id
	end
	local views = Host.loc_shown(ids)
	if views == nil then
		return nil
	end
	local best: Loc? = nil
	local best_distance = math.huge
	for i, loc in ipairs(near) do
		local view = views[i]
		local d = Objects.distance(loc, me)
		if view and table.find(view.actions, BoatSelection.BOARD_OPTION) and d < best_distance then
			best, best_distance = loc, d
		end
	end
	return best
end

function BoatSelection.nearest_shipwright(): Npc?
	local me = Player.position()
	local all = Npcs.find()
	if me == nil or all == nil or #all == 0 then
		return nil
	end
	local ids: { number } = {}
	for i, npc in ipairs(all) do
		ids[i] = npc.id
	end
	local options = Host.npc_actions(ids)
	if options == nil then
		return nil
	end
	local best: Npc? = nil
	local best_distance = math.huge
	for _, npc in ipairs(all) do
		local d = Npcs.distance(npc, me)
		if table.find(options[npc.id] or {}, BoatSelection.SHIPWRIGHT_OPTION) and d < best_distance then
			best, best_distance = npc, d
		end
	end
	return best
end

local function prepare(mode: Mode): (boolean?, string?)
	if BoatSelection.is_open(mode) then
		return true, nil
	end
	if Sailing.is_aboard() then
		return false, "aboard a boat"
	end
	if not Toplevel.escape_clear() then
		return false, "another interface is open"
	end
	return nil, nil
end

local function opened(mode: Mode, picked: boolean, what: string, option: string): (boolean, string?)
	if not picked then
		return false, `couldn't use {option} on the {what}`
	end
	Widgets.wait_for(function(): boolean
		return BoatSelection.is_open(mode) or BankpinKeypad.is_open()
	end, BoatSelection.OPEN_TIMEOUT_MS, BoatSelection.POLL_MS)
	if BankpinKeypad.is_open() then
		local entered = BankpinKeypad.enter()
		if entered ~= "entered" then
			BankpinKeypad.close()
			return false, `the bank PIN couldn't be entered ({entered})`
		end
	end
	if not BoatSelection.wait_open(mode) then
		return false, `the {mode} window didn't open`
	end
	return true, nil
end

function BoatSelection.open_board(gangplank: Loc?, walk: boolean?): (boolean, string?)
	local done, why = prepare("board")
	if done ~= nil then
		return done, why
	end
	local target = gangplank or BoatSelection.nearest_gangplank()
	if target == nil then
		return false, "no gangplank to board from around"
	end
	local picked = if walk ~= false
		then Objects.approach(target, BoatSelection.BOARD_OPTION)
		else Objects.interact(target, BoatSelection.BOARD_OPTION)
	return opened("board", picked, "gangplank", BoatSelection.BOARD_OPTION)
end

function BoatSelection.open_recover(shipwright: Npc?, walk: boolean?): (boolean, string?)
	local done, why = prepare("recover")
	if done ~= nil then
		return done, why
	end
	local target = shipwright or BoatSelection.nearest_shipwright()
	if target == nil then
		return false, "no shipwright around"
	end
	local picked = if walk ~= false
		then Npcs.approach(target, BoatSelection.SHIPWRIGHT_OPTION)
		else Npcs.interact(target, BoatSelection.SHIPWRIGHT_OPTION)
	return opened("recover", picked, "shipwright", BoatSelection.SHIPWRIGHT_OPTION)
end

return BoatSelection
