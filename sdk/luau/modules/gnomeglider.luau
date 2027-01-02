--!strict
local Host = require("@volcren/host")
local widget = Host.widget
local sleep = Host.sleep
type Widget = Host.Widget
type Npc = Host.Npc
type Tile = { x: number, y: number, plane: number? }
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Mouse = require("@volcren/mouse")
local Npcs = require("@volcren/npcs")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Gnomeglider = {}

Gnomeglider.GROUP = 138
Gnomeglider.LAST_COMPONENT = 40
Gnomeglider.CLOSE = 26
Gnomeglider.OPTION = "Glider"

Gnomeglider.OPEN_TIMEOUT_MS = 3000
Gnomeglider.HOVER_TIMEOUT_MS = 800
Gnomeglider.CONFIRM_TIMEOUT_MS = 4000
Gnomeglider.POLL_MS = 50
Gnomeglider.SETTLE_MS = 150
Gnomeglider.OPEN_SETTLE_MS = { 250, 500 }

Gnomeglider.PILOT_RANGE = 12
Gnomeglider.PILOT_ASK_LIMIT = 8
Gnomeglider.PILOT_HOVER_MS = 350

export type Site =
	"Ta Quir Priw"
	| "Sindarpos"
	| "Lemanto Andra"
	| "Kar-Hewo"
	| "Gandius"
	| "Lemantolly Undri"
	| "Ookookolly Undri"

Gnomeglider.Site = table.freeze({
	TaQuirPriw = "Ta Quir Priw",
	Sindarpos = "Sindarpos",
	LemantoAndra = "Lemanto Andra",
	KarHewo = "Kar-Hewo",
	Gandius = "Gandius",
	LemantollyUndri = "Lemantolly Undri",
	OokookollyUndri = "Ookookolly Undri",
}) :: {
	TaQuirPriw: "Ta Quir Priw",
	Sindarpos: "Sindarpos",
	LemantoAndra: "Lemanto Andra",
	KarHewo: "Kar-Hewo",
	Gandius: "Gandius",
	LemantollyUndri: "Lemantolly Undri",
	OokookollyUndri: "Ookookolly Undri",
}

export type Destination = {
	name: string,
	area: Widget,
}

function Gnomeglider.is_open(): boolean
	return Toplevel.is_open(Gnomeglider.GROUP)
end

function Gnomeglider.wait_open(timeout_ms: number?): boolean
	return Widgets.wait_for(Gnomeglider.is_open, timeout_ms or Gnomeglider.OPEN_TIMEOUT_MS, Gnomeglider.POLL_MS)
end

function Gnomeglider.destinations(): { Destination }?
	if not Gnomeglider.is_open() then
		return nil
	end
	local found: { Destination } = {}
	for child = 0, Gnomeglider.LAST_COMPONENT do
		local w = widget(Gnomeglider.GROUP, child)
		if w ~= nil and w.kind == 6 and not w.hidden and w.action ~= nil and w.action ~= "" and w.action ~= "Close" then
			table.insert(found, { name = w.action, area = w })
		end
	end
	table.sort(found, function(a: Destination, b: Destination)
		return a.area.y < b.area.y
	end)
	return found
end

function Gnomeglider.names(): { string }?
	local all = Gnomeglider.destinations()
	return if all then Widgets.names(all) else nil
end

function Gnomeglider.find(name: string): Destination?
	local all = Gnomeglider.destinations()
	if all == nil then
		return nil
	end
	return Widgets.find_by_name(all, name, function(d: Destination): string?
		return d.name
	end)
end

function Gnomeglider.select(site: Site): boolean
	local d = Gnomeglider.find(site)
	if d == nil then
		return false
	end
	Mouse.move(d.area)
	sleep(Gnomeglider.SETTLE_MS)
	local entry = Minimenu.wait_entry({ "Cancel", "Close" }, Gnomeglider.HOVER_TIMEOUT_MS, Gnomeglider.POLL_MS)
	if entry == nil or entry.option ~= d.name then
		Log.log("Gnomeglider", `the menu didn't offer {d.name}`)
		return false
	end
	Mouse.click()
	if Widgets.wait_gone(Gnomeglider.is_open, Gnomeglider.CONFIRM_TIMEOUT_MS, Gnomeglider.POLL_MS) then
		return true
	end
	Log.log("Gnomeglider", `clicking {d.name} left the map open`)
	return false
end

function Gnomeglider.close_button(): Widget?
	local w = widget(Gnomeglider.GROUP, Gnomeglider.CLOSE)
	if w == nil or w.hidden or not Gnomeglider.is_open() then
		return nil
	end
	return w
end

function Gnomeglider.close(key_probability: number?): boolean
	return Toplevel.close(Gnomeglider.GROUP, Gnomeglider.close_button, Toplevel.escape_chance(key_probability))
end

function Gnomeglider.find_pilot(near: Tile?, range: number?): Npc?
	local at = near or Walker.position()
	if at == nil then
		return nil
	end
	local reach = range or Gnomeglider.PILOT_RANGE
	type Candidate = { npc: Npc, distance: number }
	local candidates: { Candidate } = {}
	for _, n in ipairs(Host.npcs() or {}) do
		local d = math.max(math.abs(n.x - at.x), math.abs(n.y - at.y))
		if d <= reach then
			table.insert(candidates, { npc = n, distance = d })
		end
	end
	table.sort(candidates, function(a: Candidate, b: Candidate)
		return a.distance < b.distance
	end)
	for i, c in ipairs(candidates) do
		if i > Gnomeglider.PILOT_ASK_LIMIT then
			break
		end
		if Npcs.hover(c.npc) then
			sleep(Gnomeglider.PILOT_HOVER_MS)
			for _, entry in ipairs(Minimenu.entries() or {}) do
				if entry.option == Gnomeglider.OPTION then
					return c.npc
				end
			end
		end
	end
	return nil
end

function Gnomeglider.open(npc: Npc?, walk: boolean?): (boolean, string?)
	if Gnomeglider.is_open() then
		return true, nil
	end
	if not Toplevel.escape_clear() then
		return false, "another interface is open"
	end
	local target = npc or Gnomeglider.find_pilot()
	if target == nil then
		Log.log("Gnomeglider", "no glider pilot around")
		return false, "no glider pilot nearby"
	end
	local picked: boolean
	if walk ~= false then
		picked = Npcs.approach(target, Gnomeglider.OPTION)
	else
		picked = Npcs.interact(target, Gnomeglider.OPTION)
	end
	if not picked then
		local offered = false
		for _, entry in ipairs(Minimenu.entries() or {}) do
			if entry.option == Gnomeglider.OPTION then
				offered = true
				break
			end
		end
		if not offered or not Minimenu.select(Gnomeglider.OPTION) then
			return false, `couldn't {Gnomeglider.OPTION} the pilot`
		end
	end
	if not Gnomeglider.wait_open() then
		return false, "the map didn't open"
	end
	Random.sleep(Gnomeglider.OPEN_SETTLE_MS[1], Gnomeglider.OPEN_SETTLE_MS[2])
	return true, nil
end

return Gnomeglider
