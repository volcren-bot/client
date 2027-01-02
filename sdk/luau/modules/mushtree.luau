--!strict
local Host = require("@volcren/host")
local widget = Host.widget
type Widget = Host.Widget
type Loc = Host.Loc
local Biometrics = require("@volcren/biometrics")
local Keyboard = require("@volcren/keyboard")
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Mouse = require("@volcren/mouse")
local Objects = require("@volcren/objects")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Mushtree = {}

Mushtree.GROUP = 608
Mushtree.FRAME = 1
Mushtree.CLOSE_INDEX = 13
Mushtree.OBJECT = "Magic Mushtree"
Mushtree.OPTION = "Use"
Mushtree.CONTINUE = "Continue"
Mushtree.MAX_TREES = 4

Mushtree.KEY_CHANCE = 0.5

Mushtree.OPEN_TIMEOUT_MS = 3000
Mushtree.CONFIRM_TIMEOUT_MS = 4000
Mushtree.POLL_MS = 50
Mushtree.SETTLE_MS = { 250, 500 }

export type Tree = "House on the Hill" | "Verdant Valley" | "Sticky Swamp" | "Mushroom Meadow"

Mushtree.Tree = table.freeze({
	HouseOnTheHill = "House on the Hill",
	VerdantValley = "Verdant Valley",
	StickySwamp = "Sticky Swamp",
	MushroomMeadow = "Mushroom Meadow",
}) :: {
	HouseOnTheHill: "House on the Hill",
	VerdantValley: "Verdant Valley",
	StickySwamp: "Sticky Swamp",
	MushroomMeadow: "Mushroom Meadow",
}

export type Destination = {
	number: number,
	name: string,
	panel: Widget,
}

function Mushtree.is_open(): boolean
	return Toplevel.is_open(Mushtree.GROUP)
end

function Mushtree.wait_open(timeout_ms: number?): boolean
	return Widgets.wait_for(Mushtree.is_open, timeout_ms or Mushtree.OPEN_TIMEOUT_MS, Mushtree.POLL_MS)
end

local function split(text: string): (number?, string?)
	local plain = string.gsub(text, "<[^>]*>", "")
	local number, name = string.match(plain, "^%s*(%d+)%.%s*(.-)%s*$")
	return if number then tonumber(number) else nil, name
end

function Mushtree.destinations(): { Destination }?
	if not Mushtree.is_open() then
		return nil
	end
	local found: { Destination } = {}
	for child = 0, 120 do
		local text = widget(Mushtree.GROUP, child)
		if text ~= nil and text.kind == 4 and not text.hidden and text.text ~= nil then
			local number, name = split(text.text)
			local panel = widget(Mushtree.GROUP, child - 2)
			if number ~= nil and name ~= nil and name ~= "" and panel ~= nil and not panel.hidden then
				table.insert(found, { number = number, name = name, panel = panel })
			end
		end
	end
	table.sort(found, function(a: Destination, b: Destination)
		return a.number < b.number
	end)
	return found
end

function Mushtree.names(): { string }?
	local all = Mushtree.destinations()
	return if all then Widgets.names(all) else nil
end

function Mushtree.find(name: string): Destination?
	local all = Mushtree.destinations()
	if all == nil then
		return nil
	end
	return Widgets.find_by_name(all, name, function(d: Destination): string?
		return d.name
	end)
end

function Mushtree.select(tree: Tree, key_probability: number?): string?
	local name: string = tree
	local d = Mushtree.find(name)
	if d == nil then
		return nil
	end
	local probability = if key_probability ~= nil and key_probability > 0
		then key_probability
		else Biometrics.random_double(Mushtree.KEY_CHANCE)
	if d.number >= 1 and d.number <= Mushtree.MAX_TREES and Random.chance(probability) then
		Keyboard.key_press(Keyboard.keys.NUM_0 + d.number)
		if Widgets.wait_gone(Mushtree.is_open, Mushtree.CONFIRM_TIMEOUT_MS, Mushtree.POLL_MS) then
			return "key"
		end
		Log.log("Mushtree", `key {d.number} to {d.name} left the list open`)
		if not Mushtree.is_open() then
			return "key"
		end
		local refreshed = Mushtree.find(name)
		if refreshed == nil then
			return nil
		end
		d = refreshed
	end
	Mouse.click(d.panel)
	if Widgets.wait_gone(Mushtree.is_open, Mushtree.CONFIRM_TIMEOUT_MS, Mushtree.POLL_MS) then
		return "click"
	end
	Log.log("Mushtree", `clicking {d.name} left the list open`)
	return nil
end

function Mushtree.close_button(): Widget?
	return Widgets.shown_child(Mushtree.GROUP, Mushtree.FRAME, Mushtree.CLOSE_INDEX)
end

function Mushtree.close(key_probability: number?): boolean
	return Toplevel.close(Mushtree.GROUP, Mushtree.close_button, Toplevel.escape_chance(key_probability))
end

function Mushtree.nearest(): Loc?
	local me = Walker.position()
	if me == nil then
		return nil
	end
	return Objects.nearest_of({ Mushtree.OBJECT }, me)
end

function Mushtree.open(tree: Loc?, walk: boolean?): boolean
	if Mushtree.is_open() then
		return true
	end
	if not Toplevel.escape_clear() then
		return false
	end
	local target = tree or Mushtree.nearest()
	if target == nil then
		Log.log("Mushtree", "no magic mushtree around")
		return false
	end
	local picked: boolean
	if walk ~= false then
		picked = Objects.approach(target, Mushtree.OPTION)
	else
		picked = Objects.interact(target, Mushtree.OPTION)
	end
	if not picked then
		local uptext = Minimenu.uptext()
		if uptext == nil or not string.find(string.lower(uptext), "mushtree", 1, true) then
			return false
		end
		if not Minimenu.select(Mushtree.OPTION) then
			return false
		end
	end
	if not Mushtree.wait_open() then
		return false
	end
	Random.sleep(Mushtree.SETTLE_MS[1], Mushtree.SETTLE_MS[2])
	return true
end

return Mushtree
