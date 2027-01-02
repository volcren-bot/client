--!strict
local Host = require("@volcren/host")
type Widget = Host.Widget
local Interact = require("@volcren/interact")
local Magic = require("@volcren/magic")
local Minimenu = require("@volcren/minimenu")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")

local AstralContact = {}

AstralContact.SPELL = "Astral Contact"
AstralContact.GROUP = 75
AstralContact.VIEW = 3
AstralContact.LIST = 4
AstralContact.OPEN_MS = 8000
AstralContact.MENU_MS = { 250, 500 }
AstralContact.NOTCH_PIXELS = 79
AstralContact.MAX_SCROLLS = 12
AstralContact.ENTRY_INSET = 12

function AstralContact.can_cast(): boolean
	return Magic.can_cast(AstralContact.SPELL)
end

function AstralContact.is_open(): boolean
	return Toplevel.is_open(AstralContact.GROUP)
end

function AstralContact.entry(name: string): Widget?
	local kids = Host.widget_children(AstralContact.GROUP, AstralContact.LIST) or {}
	for i = 3, #kids, 3 do
		if kids[i].text == name then
			return kids[i - 2]
		end
	end
	return nil
end

function AstralContact.scroll_to(name: string): Widget?
	return Widgets.scroll_to({
		view = function(): Widget?
			return Host.widget(AstralContact.GROUP, AstralContact.VIEW)
		end,
		find = function(): Widget?
			return AstralContact.entry(name)
		end,
		area = function(found: Widget): Widget
			return found
		end,
		notches = Widgets.notches(AstralContact.NOTCH_PIXELS, 3),
		pause = { 150, 300 },
		tries = AstralContact.MAX_SCROLLS,
	})
end

function AstralContact.shortcut(options: { string }): string?
	if not Magic.hover(AstralContact.SPELL) then
		return nil
	end
	Random.sleep(AstralContact.MENU_MS[1], AstralContact.MENU_MS[2])
	for _, option in options do
		if Minimenu.has(option) then
			return option
		end
	end
	return nil
end

local function listed(names: string | { string }): { string }
	return if type(names) == "string" then { names } else names
end

local function offered(names: { string }): string?
	for _, name in names do
		if AstralContact.entry(name) then
			return name
		end
	end
	return nil
end

function AstralContact.from_list(names: string | { string }): (boolean, string?, string?)
	if not Magic.cast(AstralContact.SPELL) then
		return false, `couldn't cast {AstralContact.SPELL}`, nil
	end
	if not Widgets.wait_for(AstralContact.is_open, AstralContact.OPEN_MS, 100) then
		return false, "the contact list didn't open", nil
	end
	Random.sleep(300, 700)
	local wanted = listed(names)
	local name = offered(wanted)
	local entry = if name then AstralContact.scroll_to(name) else nil
	if name == nil or entry == nil then
		return false, `{table.concat(wanted, " or ")} isn't in the contact list`, nil
	end
	local inset = AstralContact.ENTRY_INSET
	local ok = Interact.with({
		x1 = entry.x + inset,
		y1 = entry.y + inset,
		x2 = entry.x + entry.width - inset,
		y2 = entry.y + entry.height - inset,
	}, `Contact {name}`, nil, false)
	return ok, if ok then nil else `couldn't pick {name}`, if ok then name else nil
end

function AstralContact.contact(names: string | { string }, shortcuts: { string }?): (boolean, string?, string?)
	if not Toplevel.escape_clear() then
		return false, "an interface is in the way", nil
	end
	if not (Magic.is_open() or Magic.open()) then
		return false, "the spellbook didn't open", nil
	end
	if not AstralContact.can_cast() then
		return false, `{AstralContact.SPELL} can't be cast`, nil
	end
	local option = AstralContact.shortcut(shortcuts or listed(names))
	if option then
		if not Magic.interact(AstralContact.SPELL, option) then
			return false, `couldn't pick {option} on {AstralContact.SPELL}`, nil
		end
		return true, nil, option
	end
	local ok, why, name = AstralContact.from_list(names)
	return ok, why, if ok then `Contact {name}` else nil
end

return AstralContact
