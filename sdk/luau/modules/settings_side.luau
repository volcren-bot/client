--!strict
local Host = require("@volcren/host")
local widget = Host.widget
type Widget = Host.Widget
local Log = require("@volcren/log")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")
local SidePanels = require("@volcren/side_panels")
local Varbits = require("@volcren/varbits")
local Varps = require("@volcren/varps")
local Widgets = require("@volcren/widgets")

export type Layout = "fixed" | "resizable_classic" | "resizable_modern"
export type AttackOption = "depends_on_level" | "right_click" | "left_click" | "hidden" | "clanmates_right_click"

local SettingsSide = {
	GROUP = 116,
	TITLE = 2,
	CONTROLS_TAB = 58,
	DISPLAY_TAB = 67,
	SKULL_PREVENTION = 5,
	LAYOUT_DROPDOWN = 27,
	LAYOUT_LIST = 40,
	CONTROLS_TITLE = "Controls Settings",
	DISPLAY_TITLE = "Display Settings",
	SKULL_PREVENTION_VARBIT = 13131,
	PLAYER_ATTACK_DROPDOWN = 6,
	NPC_ATTACK_DROPDOWN = 7,
	PLAYER_ATTACK_LIST = 38,
	NPC_ATTACK_LIST = 39,
	PLAYER_ATTACK_VARP = 1107,
	NPC_ATTACK_VARP = 1306,
}

SettingsSide.ROOTS = {
	fixed = 548,
	resizable_classic = 161,
	resizable_modern = 164,
}

SettingsSide.LAYOUT_OPTIONS = {
	fixed = "Fixed - Classic layout",
	resizable_classic = "Resizable - Classic layout",
	resizable_modern = "Resizable - Modern layout",
}

SettingsSide.ATTACK_OPTIONS = {
	depends_on_level = "Depends on combat levels",
	right_click = "Always right-click",
	left_click = "Left-click where available",
	hidden = "Hidden",
	clanmates_right_click = "Right-click for clanmates",
}

local ATTACK_VALUES: { [number]: AttackOption } = {
	[0] = "depends_on_level",
	[1] = "right_click",
	[2] = "left_click",
	[3] = "hidden",
	[4] = "clanmates_right_click",
}

local POLL_MS = 100
local OPEN_TIMEOUT_MS = 1800
local SWITCH_TIMEOUT_MS = 4000
local SETTLE_MS = { 150, 450 }

function SettingsSide.is_open(): boolean
	return SidePanels.is_open(SidePanels.SETTINGS_SIDE)
end

function SettingsSide.layout(): Layout?
	local root = Host.game_state().root_interface
	for layout: Layout, id in SettingsSide.ROOTS do
		if id == root then
			return layout
		end
	end
	return nil
end

local function shows(title: string): boolean
	if not SettingsSide.is_open() then
		return false
	end
	local shown = widget(SettingsSide.GROUP, SettingsSide.TITLE)
	return shown ~= nil and shown.text == title
end

local function open_tab(tab: number, title: string): boolean
	if shows(title) then
		return true
	end
	if not SidePanels.open(SidePanels.SETTINGS_SIDE) then
		return false
	end
	if shows(title) then
		return true
	end
	if not Widgets.click(SettingsSide.GROUP, tab) then
		Log.log("SettingsSide", `the {title} tab isn't available`)
		return false
	end
	if Widgets.wait_until(function(): boolean
		return shows(title)
	end, OPEN_TIMEOUT_MS, POLL_MS) then
		return true
	end
	Log.log("SettingsSide", `the {title} didn't open`)
	return false
end

function SettingsSide.open_display(): boolean
	return open_tab(SettingsSide.DISPLAY_TAB, SettingsSide.DISPLAY_TITLE)
end

function SettingsSide.prevents_skull(): boolean?
	local value = Varbits.get(SettingsSide.SKULL_PREVENTION_VARBIT)
	return if value == nil then nil else value == 1
end

function SettingsSide.set_skull_prevention(on: boolean): boolean
	if SettingsSide.prevents_skull() == on then
		return true
	end
	if not open_tab(SettingsSide.CONTROLS_TAB, SettingsSide.CONTROLS_TITLE) then
		return false
	end
	if not Widgets.click(SettingsSide.GROUP, SettingsSide.SKULL_PREVENTION) then
		Log.log("SettingsSide", "the skull prevention button isn't available")
		return false
	end
	if
		Widgets.wait_until(function(): boolean
			return SettingsSide.prevents_skull() == on
		end, SWITCH_TIMEOUT_MS, POLL_MS)
	then
		return true
	end
	Log.log("SettingsSide", `skull prevention didn't turn {if on then "on" else "off"}`)
	return false
end

local function list_open(list: number): boolean
	local w = widget(SettingsSide.GROUP, list)
	return w ~= nil and not w.hidden
end

local function option(list: number, text: string): Widget?
	for _, k in Host.widget_children(SettingsSide.GROUP, list) or {} do
		if k.text == text and not k.hidden then
			return k
		end
	end
	return nil
end

local function choose(name: string, dropdown: number, list: number, text: string): boolean
	if not list_open(list) then
		local box = Widgets.shown_child(SettingsSide.GROUP, dropdown, 1)
		if box == nil then
			Log.log("SettingsSide", `the {name} dropdown isn't available`)
			return false
		end
		Mouse.click(box)
		if not Widgets.wait_until(function(): boolean
			return list_open(list)
		end, OPEN_TIMEOUT_MS, POLL_MS) then
			Log.log("SettingsSide", `the {name} list didn't open`)
			return false
		end
		Random.sleep(SETTLE_MS[1], SETTLE_MS[2])
	end
	local choice = option(list, text)
	if choice == nil then
		Log.log("SettingsSide", `the {name} list has no {text}`)
		return false
	end
	Mouse.click(choice)
	return true
end

function SettingsSide.set_layout(layout: Layout): boolean
	local root = SettingsSide.ROOTS[layout]
	if root == nil then
		Log.log("SettingsSide", `unknown layout: {layout}`)
		return false
	end
	if SettingsSide.layout() == layout then
		return true
	end
	if not SettingsSide.open_display() then
		return false
	end
	if
		not choose(
			"layout",
			SettingsSide.LAYOUT_DROPDOWN,
			SettingsSide.LAYOUT_LIST,
			SettingsSide.LAYOUT_OPTIONS[layout]
		)
	then
		return false
	end
	if
		Widgets.wait_until(function(): boolean
			return Host.game_state().root_interface == root
		end, SWITCH_TIMEOUT_MS, POLL_MS)
	then
		return true
	end
	Log.log("SettingsSide", `the layout didn't change to {layout}`)
	return false
end

local function attack_option(varp: number): AttackOption?
	local value = Varps.get(varp)
	return if value == nil then nil else ATTACK_VALUES[value]
end

function SettingsSide.player_attack_option(): AttackOption?
	return attack_option(SettingsSide.PLAYER_ATTACK_VARP)
end

function SettingsSide.npc_attack_option(): AttackOption?
	return attack_option(SettingsSide.NPC_ATTACK_VARP)
end

local function set_attack_option(
	name: string,
	varp: number,
	dropdown: number,
	list: number,
	choice: AttackOption
): boolean
	if attack_option(varp) == choice then
		return true
	end
	local text: string? = SettingsSide.ATTACK_OPTIONS[choice]
	if text == nil then
		Log.log("SettingsSide", `unknown {name} option: {choice}`)
		return false
	end
	if not open_tab(SettingsSide.CONTROLS_TAB, SettingsSide.CONTROLS_TITLE) then
		return false
	end
	if not choose(name, dropdown, list, text) then
		return false
	end
	if
		Widgets.wait_until(function(): boolean
			return attack_option(varp) == choice
		end, SWITCH_TIMEOUT_MS, POLL_MS)
	then
		return true
	end
	Log.log("SettingsSide", `the {name} options didn't change to {text}`)
	return false
end

function SettingsSide.set_player_attack_option(choice: AttackOption): boolean
	return set_attack_option(
		"player attack",
		SettingsSide.PLAYER_ATTACK_VARP,
		SettingsSide.PLAYER_ATTACK_DROPDOWN,
		SettingsSide.PLAYER_ATTACK_LIST,
		choice
	)
end

function SettingsSide.set_npc_attack_option(choice: AttackOption): boolean
	if choice == "clanmates_right_click" then
		Log.log("SettingsSide", "the NPC attack options have no Right-click for clanmates")
		return false
	end
	return set_attack_option(
		"NPC attack",
		SettingsSide.NPC_ATTACK_VARP,
		SettingsSide.NPC_ATTACK_DROPDOWN,
		SettingsSide.NPC_ATTACK_LIST,
		choice
	)
end

function SettingsSide.show_npc_attack(): boolean
	if SettingsSide.npc_attack_option() ~= "hidden" then
		return true
	end
	Log.log("SettingsSide", "the NPC attack options are hidden: switching them to Left-click where available")
	return SettingsSide.set_npc_attack_option("left_click")
end

return SettingsSide
