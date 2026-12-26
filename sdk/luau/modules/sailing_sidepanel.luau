--!strict
local Host = require("@volcren/host")
local widget = Host.widget
type Widget = Host.Widget
type MenuEntry = Host.MenuEntry
local Biometrics = require("@volcren/biometrics")
local Chat = require("@volcren/chat")
local Geometry = require("@volcren/geometry")
local Interact = require("@volcren/interact")
local Inventory = require("@volcren/inventory")
local Log = require("@volcren/log")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")
local Sailing = require("@volcren/sailing")
local SidePanels = require("@volcren/side_panels")
local Widgets = require("@volcren/widgets")
local Box = Geometry.Box

export type Section = "facilities" | "stats" | "crewmates"

local SailingSidepanel = {}

SailingSidepanel.GROUP = 937
SailingSidepanel.HEADER = 1
SailingSidepanel.COMBAT_INDEX = 11
SailingSidepanel.NAME = 2
SailingSidepanel.CONTROLS = 25
SailingSidepanel.COMBAT_GROUP = 593
SailingSidepanel.SAILING_CHILD = 48
SailingSidepanel.VIEW_OPTION = "View"
SailingSidepanel.SECTION_BUTTONS = table.freeze({
	facilities = 33,
	stats = 34,
	crewmates = 35,
} :: { [Section]: number })
SailingSidepanel.SECTION_OPTIONS = table.freeze({
	facilities = "Facilities",
	stats = "Stats",
	crewmates = "Crewmates",
} :: { [Section]: string })
SailingSidepanel.SECTIONS =
	table.freeze({ [0] = "facilities", [1] = "stats", [2] = "crewmates" } :: { [number]: Section })
SailingSidepanel.AVAILABLE_VARBIT = 19153
SailingSidepanel.SHOWN_VARBIT = 19151
SailingSidepanel.SECTION_VARBIT = 19152
SailingSidepanel.HP_VARBIT = 19181
SailingSidepanel.HP_MAX_VARBIT = 19177
SailingSidepanel.REPAIR_HP_VARBIT = 19210
SailingSidepanel.VIEWPORT = 24
SailingSidepanel.ROWS = 27
SailingSidepanel.CREW_VIEWPORT = 19
SailingSidepanel.CREW_BUTTONS = 20
SailingSidepanel.CREW_ROWS = 21
SailingSidepanel.BACK = 29
SailingSidepanel.REPAIRS_ROW = "Repairs:"
SailingSidepanel.ASSIGN_OPTION = "Assign"
SailingSidepanel.UNASSIGN_OPTION = "Unassign"
SailingSidepanel.BACK_OPTION = "Back"
SailingSidepanel.DECKHANDINESS = "D(%d+)"
SailingSidepanel.HOOK_ICON = 7073
SailingSidepanel.CREW_SLOT_VARBIT = 19468
SailingSidepanel.CREW_POSITION_VARBIT = 19478
SailingSidepanel.CREW_SLOTS = 5
SailingSidepanel.MAX_SCROLLS = 8
SailingSidepanel.MAX_STILL_SCROLLS = 2
SailingSidepanel.BOAT_TYPE_VARBIT = 19259
SailingSidepanel.RAFT = 0
SailingSidepanel.KIT = "repair kit"
SailingSidepanel.APPLY_OPTION = "Apply"

SailingSidepanel.SWITCH_TIMEOUT_MS = 2400
SailingSidepanel.POLL_MS = 100
SailingSidepanel.SCROLL_TIMEOUT_MS = 800
SailingSidepanel.SCROLL_POLL_MS = 40

local function owns(group: number, child: number): (MenuEntry) -> boolean
	local id = group * 65536 + child
	return function(entry: MenuEntry): boolean
		return entry.id == id
	end
end

local function wait(check: () -> boolean): boolean
	return Widgets.wait_for(check, SailingSidepanel.SWITCH_TIMEOUT_MS, SailingSidepanel.POLL_MS)
end

function SailingSidepanel.is_available(): boolean
	return Host.varbit(SailingSidepanel.AVAILABLE_VARBIT) == 1
end

function SailingSidepanel.is_shown(): boolean
	return SailingSidepanel.is_available() and Host.varbit(SailingSidepanel.SHOWN_VARBIT) == 1
end

function SailingSidepanel.is_open(): boolean
	return SailingSidepanel.is_shown() and SidePanels.is_open(SidePanels.COMBAT_INTERFACE)
end

function SailingSidepanel.section(): Section?
	if not SailingSidepanel.is_available() then
		return nil
	end
	local value = Host.varbit(SailingSidepanel.SECTION_VARBIT)
	return if value == nil then nil else SailingSidepanel.SECTIONS[value]
end

function SailingSidepanel.hp(): (number?, number?)
	if not Sailing.is_aboard() then
		return nil, nil
	end
	return (Host.varbit(SailingSidepanel.HP_VARBIT)), (Host.varbit(SailingSidepanel.HP_MAX_VARBIT))
end

function SailingSidepanel.repair_hp(): number
	return Host.varbit(SailingSidepanel.REPAIR_HP_VARBIT) or 0
end

function SailingSidepanel.boat_name(): string?
	if not Sailing.is_aboard() or not SailingSidepanel.is_open() then
		return nil
	end
	local name = Widgets.shown_child(SailingSidepanel.GROUP, SailingSidepanel.NAME, 0)
	return if name and name.text then Chat.clean(name.text) else nil
end

local function toggle(group: number, child: number, button: Widget?, shown: boolean): boolean
	if button == nil or button.hidden then
		Log.log("SailingSidepanel", "the view button isn't shown")
		return false
	end
	if not Interact.with(button, SailingSidepanel.VIEW_OPTION, owns(group, child), false) then
		return false
	end
	if wait(function(): boolean
		return SailingSidepanel.is_shown() == shown
	end) then
		return true
	end
	Log.log("SailingSidepanel", `the {if shown then "sailing" else "combat"} view didn't show`)
	return false
end

function SailingSidepanel.open(): boolean
	if not SailingSidepanel.is_available() then
		Log.log("SailingSidepanel", "the sailing panel isn't available")
		return false
	end
	if not SidePanels.open(SidePanels.COMBAT_INTERFACE) then
		return false
	end
	if SailingSidepanel.is_shown() then
		return true
	end
	return toggle(
		SailingSidepanel.COMBAT_GROUP,
		SailingSidepanel.SAILING_CHILD,
		widget(SailingSidepanel.COMBAT_GROUP, SailingSidepanel.SAILING_CHILD),
		true
	)
end

function SailingSidepanel.open_combat(): boolean
	if not SidePanels.open(SidePanels.COMBAT_INTERFACE) then
		return false
	end
	if not SailingSidepanel.is_shown() then
		return true
	end
	return toggle(
		SailingSidepanel.GROUP,
		SailingSidepanel.HEADER,
		Widgets.shown_child(SailingSidepanel.GROUP, SailingSidepanel.HEADER, SailingSidepanel.COMBAT_INDEX),
		false
	)
end

function SailingSidepanel.open_section(section: Section): boolean
	if not SailingSidepanel.open() then
		return false
	end
	if SailingSidepanel.section() == section then
		return true
	end
	local child = SailingSidepanel.SECTION_BUTTONS[section]
	local button = widget(SailingSidepanel.GROUP, child)
	if button == nil or button.hidden then
		Log.log("SailingSidepanel", `the {section} button isn't shown`)
		return false
	end
	if
		not Interact.with(button, SailingSidepanel.SECTION_OPTIONS[section], owns(SailingSidepanel.GROUP, child), false)
	then
		return false
	end
	if wait(function(): boolean
		return SailingSidepanel.section() == section
	end) then
		return true
	end
	Log.log("SailingSidepanel", `the {section} section didn't open`)
	return false
end

local function shown_children(child: number): { Widget }
	local shown: { Widget } = {}
	for _, w in ipairs(Host.widget_children(SailingSidepanel.GROUP, child) or {}) do
		if not w.hidden then
			table.insert(shown, w)
		end
	end
	return shown
end

local function beside(button: Widget, text: Widget): boolean
	local middle = text.y + text.height / 2
	return middle >= button.y and middle < button.y + button.height
end

local function assign_button(row: Widget): Widget?
	for _, w in ipairs(shown_children(SailingSidepanel.CONTROLS)) do
		if w.action == SailingSidepanel.ASSIGN_OPTION and beside(w, row) then
			return w
		end
	end
	return nil
end

local function scrolled(find: () -> Widget?, from: number): boolean
	local last = from
	return Widgets.wait_for(function(): boolean
		local button = find()
		local y = if button then button.y else from
		local settled = y ~= from and y == last
		last = y
		return settled
	end, SailingSidepanel.SCROLL_TIMEOUT_MS, SailingSidepanel.SCROLL_POLL_MS)
end

local function scroll_into_view(find: () -> Widget?, what: string, view: number?): Widget?
	wait(function(): boolean
		return find() ~= nil
	end)
	local still = 0
	for _ = 0, SailingSidepanel.MAX_SCROLLS do
		local button = find()
		local viewport = widget(SailingSidepanel.GROUP, view or SailingSidepanel.VIEWPORT)
		if button == nil or viewport == nil then
			Log.log("SailingSidepanel", `the panel has no {what} button`)
			return nil
		end
		if button.y >= viewport.y and button.y + button.height <= viewport.y + viewport.height then
			return button
		end
		if still >= SailingSidepanel.MAX_STILL_SCROLLS then
			break
		end
		Mouse.scroll(Biometrics.random_mode_integer(2, 1, 3), button.y > viewport.y, Box.from_area(viewport))
		still = if scrolled(find, button.y) then 0 else still + 1
		Random.sleep(80, 250)
	end
	Log.log("SailingSidepanel", `couldn't scroll the {what} button into view`)
	return nil
end

local function repairs_button(): Widget?
	for _, w in ipairs(shown_children(SailingSidepanel.ROWS)) do
		if w.text and string.sub(w.text, 1, #SailingSidepanel.REPAIRS_ROW) == SailingSidepanel.REPAIRS_ROW then
			return assign_button(w)
		end
	end
	return nil
end

local function facility_button(icon: number, nth: number): Widget?
	local seen = 0
	for _, w in ipairs(shown_children(SailingSidepanel.ROWS)) do
		if w.sprite == icon then
			seen += 1
			if seen == nth then
				return assign_button(w)
			end
		end
	end
	return nil
end

local function picker_shown(): boolean
	for _, w in ipairs(shown_children(SailingSidepanel.CREW_BUTTONS)) do
		if w.action == SailingSidepanel.ASSIGN_OPTION or w.action == SailingSidepanel.UNASSIGN_OPTION then
			return true
		end
	end
	return false
end

local function handiest_crewmate(skip: { [number]: boolean }?): Widget?
	local best: Widget? = nil
	local best_level = -1
	local rows = shown_children(SailingSidepanel.CREW_ROWS)
	local slot = 0
	for _, button in ipairs(shown_children(SailingSidepanel.CREW_BUTTONS)) do
		if button.action == SailingSidepanel.ASSIGN_OPTION then
			slot += 1
			if not (skip and skip[slot]) then
				for _, row in ipairs(rows) do
					local level = row.text and tonumber((string.match(row.text, SailingSidepanel.DECKHANDINESS)))
					if level and beside(button, row) and level > best_level then
						best, best_level = button, level
					end
				end
			end
		end
	end
	return best
end

local function leave_picker()
	for _, w in ipairs(shown_children(SailingSidepanel.BACK)) do
		if w.action == SailingSidepanel.BACK_OPTION then
			Interact.with(w, SailingSidepanel.BACK_OPTION, owns(SailingSidepanel.GROUP, SailingSidepanel.BACK), false)
			return
		end
	end
end

local function rows_shown(): boolean
	if not picker_shown() then
		return true
	end
	leave_picker()
	return wait(function(): boolean
		return not picker_shown()
	end)
end

local function assign_handiest(button: Widget, what: string, skip: { [number]: boolean }?): boolean
	if
		not Interact.with(
			button,
			SailingSidepanel.ASSIGN_OPTION,
			owns(SailingSidepanel.GROUP, SailingSidepanel.CONTROLS),
			false
		) or not wait(picker_shown)
	then
		return false
	end
	if handiest_crewmate(skip) == nil then
		Log.log("SailingSidepanel", `no crewmate is free for {what}`)
		leave_picker()
		return false
	end
	local crewmate = scroll_into_view(function(): Widget?
		return handiest_crewmate(skip)
	end, "crewmate's Assign", SailingSidepanel.CREW_VIEWPORT)
	if crewmate == nil then
		leave_picker()
		return false
	end
	return Interact.with(
		crewmate,
		SailingSidepanel.ASSIGN_OPTION,
		owns(SailingSidepanel.GROUP, SailingSidepanel.CREW_BUTTONS),
		false
	) and wait(function(): boolean
		return not picker_shown()
	end)
end

function SailingSidepanel.control_button(option: string): Widget?
	if not rows_shown() then
		return nil
	end
	return scroll_into_view(function(): Widget?
		for _, w in ipairs(shown_children(SailingSidepanel.CONTROLS)) do
			if w.action == option then
				return w
			end
		end
		return nil
	end, option)
end

function SailingSidepanel.has_crew_repairs(): boolean
	local slot = Host.varbit(Sailing.BOAT_VARBIT) or 0
	return slot > 0
		and Host.varbit(SailingSidepanel.BOAT_TYPE_VARBIT + (slot - 1) * Sailing.SLOT_STRIDE)
			~= SailingSidepanel.RAFT
end

function SailingSidepanel.apply_kit(): boolean
	for _, s in ipairs(Inventory.items() or {}) do
		if s.name and string.find(string.lower(s.name), SailingSidepanel.KIT, 1, true) then
			return Inventory.interact_slot(s.slot, SailingSidepanel.APPLY_OPTION)
				and wait(function(): boolean
					local now = Inventory.item(s.slot)
					return now == nil or now.id ~= s.id
				end)
		end
	end
	Log.log("SailingSidepanel", "no repair kit in the inventory to apply")
	return false
end

function SailingSidepanel.repair(): boolean
	if not SailingSidepanel.has_crew_repairs() then
		return SailingSidepanel.apply_kit()
	end
	if SailingSidepanel.repair_hp() <= 0 then
		return false
	end
	if not SailingSidepanel.open_section("facilities") or not rows_shown() then
		return false
	end
	local button = scroll_into_view(repairs_button, "hull repairs")
	if button == nil then
		return false
	end
	return assign_handiest(button, "hull repairs")
end

function SailingSidepanel.crewmate(slot: number): number
	return Host.varbit(SailingSidepanel.CREW_SLOT_VARBIT + slot - 1) or 0
end

function SailingSidepanel.crew_position(slot: number): number
	return Host.varbit(SailingSidepanel.CREW_POSITION_VARBIT + slot - 1) or 0
end

function SailingSidepanel.assign(icon: number, nth: number?, skip: { [number]: boolean }?): boolean
	if not SailingSidepanel.open_section("facilities") or not rows_shown() then
		return false
	end
	local row = nth or 1
	local button = scroll_into_view(function(): Widget?
		return facility_button(icon, row)
	end, `facility row {row} (icon {icon})`)
	if button == nil then
		return false
	end
	return assign_handiest(button, `facility row {row}`, skip)
end

return SailingSidepanel
