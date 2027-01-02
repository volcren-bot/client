--!strict
local Host = require("@volcren/host")
local House = require("@volcren/house")
local ListMenu = require("@volcren/list_menu")
local Objects = require("@volcren/objects")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")

local Mounted = {}

Mounted.MENU_OPTION = "Teleport menu"
Mounted.CAPE_OPTION = "Teleport"
Mounted.OPEN_TIMEOUT_MS = 8000
Mounted.CLOSE_TIMEOUT_MS = 3000
Mounted.POLL_MS = 50
Mounted.SETTLE_MS = { 250, 500 }

export type Kind = "glory" | "cape" | "talisman" | "digsite"

export type Destination = ListMenu.Destination

local menu = ListMenu.new()

Mounted.is_open = menu.is_open
Mounted.destinations = menu.destinations
Mounted.close = menu.close

function Mounted.find(name: string): Destination?
	local wanted = string.lower(name)
	local match: Destination? = nil
	for _, d in ipairs(Mounted.destinations() or {}) do
		if string.find(string.lower(d.name), wanted, 1, true) ~= nil then
			if match ~= nil then
				return nil
			end
			match = d
		end
	end
	return match
end

function Mounted.select(name: string): boolean
	local d = Mounted.find(name)
	if d == nil or not d.available then
		return false
	end
	return ListMenu.click(menu, d, Mounted.CLOSE_TIMEOUT_MS)
end

local function wait_open(): boolean
	if not Widgets.wait_for(Mounted.is_open, Mounted.OPEN_TIMEOUT_MS, Mounted.POLL_MS) then
		return false
	end
	Host.sleep(Random.int(Mounted.SETTLE_MS[1], Mounted.SETTLE_MS[2]))
	return true
end

function Mounted.teleport(kind: Kind, place: string): (boolean, string?, boolean?)
	local names = House.FURNITURE[kind]
	local loc = if names ~= nil then House.reach(names) else nil
	if loc == nil then
		return false, `no {kind} to reach in this house`, true
	end
	if kind == "glory" or kind == "cape" then
		local option = if kind == "cape" then Mounted.CAPE_OPTION else place
		if not Objects.approach(loc, option) then
			return false, `couldn't click {option}`, nil
		end
		return true, nil, nil
	end
	if not Toplevel.escape_clear() then
		return false, "another interface is open", nil
	end
	if not Objects.approach(loc, Mounted.MENU_OPTION) then
		return false, `couldn't click {Mounted.MENU_OPTION}`, nil
	end
	if not wait_open() then
		return false, "the list didn't open", nil
	end
	local d = Mounted.find(place)
	if d == nil or not d.available then
		Mounted.close()
		return false, `{place} isn't there or isn't unlocked`, true
	end
	if not Mounted.select(place) then
		Mounted.close()
		return false, `{place} couldn't be chosen`, nil
	end
	return true, nil, nil
end

return Mounted
