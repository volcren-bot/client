--!strict
local Host = require("@volcren/host")
type Loc = Host.Loc
local ListMenu = require("@volcren/list_menu")
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Objects = require("@volcren/objects")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Minecart = {}

Minecart.TITLE_PREFIX = "Minecart rides"
Minecart.CANCEL = "(Cancel)"
Minecart.OBJECT = "Minecart"
Minecart.OPTION = "Travel"

Minecart.KEY_CHANCE = 0.5

Minecart.OPEN_TIMEOUT_MS = 3000
Minecart.CONFIRM_TIMEOUT_MS = 4000
Minecart.POLL_MS = 50
Minecart.SETTLE_MS = { 250, 500 }

export type Stop =
	"Arceuus"
	| "Farming Guild"
	| "Hosidius South"
	| "Hosidius West"
	| "Kingstown"
	| "Kourend Woodland"
	| "Lovakengj"
	| "Mount Quidamortem"
	| "Northern Tundras"
	| "Port Piscarilius"
	| "Shayzien East"
	| "Shayzien West"

Minecart.Stop = table.freeze({
	Arceuus = "Arceuus",
	FarmingGuild = "Farming Guild",
	HosidiusSouth = "Hosidius South",
	HosidiusWest = "Hosidius West",
	Kingstown = "Kingstown",
	KourendWoodland = "Kourend Woodland",
	Lovakengj = "Lovakengj",
	MountQuidamortem = "Mount Quidamortem",
	NorthernTundras = "Northern Tundras",
	PortPiscarilius = "Port Piscarilius",
	ShayzienEast = "Shayzien East",
	ShayzienWest = "Shayzien West",
}) :: {
	Arceuus: "Arceuus",
	FarmingGuild: "Farming Guild",
	HosidiusSouth: "Hosidius South",
	HosidiusWest: "Hosidius West",
	Kingstown: "Kingstown",
	KourendWoodland: "Kourend Woodland",
	Lovakengj: "Lovakengj",
	MountQuidamortem: "Mount Quidamortem",
	NorthernTundras: "Northern Tundras",
	PortPiscarilius: "Port Piscarilius",
	ShayzienEast: "Shayzien East",
	ShayzienWest: "Shayzien West",
}

export type Destination = ListMenu.Destination

local menu = ListMenu.new(function(title: string): boolean
	return string.sub(title, 1, #Minecart.TITLE_PREFIX) == Minecart.TITLE_PREFIX
end, Minecart.CANCEL)

Minecart.is_open = menu.is_open
Minecart.destinations = menu.destinations
Minecart.names = menu.names
Minecart.find = menu.find
Minecart.key_code = ListMenu.key_code
Minecart.close_button = menu.close_button
Minecart.close = menu.close

function Minecart.wait_open(timeout_ms: number?): boolean
	return Widgets.wait_for(Minecart.is_open, timeout_ms or Minecart.OPEN_TIMEOUT_MS, Minecart.POLL_MS)
end

function Minecart.select(stop: Stop, key_probability: number?): string?
	return ListMenu.select(menu, stop, {
		tag = "Minecart",
		key_chance = Minecart.KEY_CHANCE,
		key_probability = key_probability,
		timeout_ms = Minecart.CONFIRM_TIMEOUT_MS,
	})
end

function Minecart.nearest(): Loc?
	local me = Walker.position()
	if me == nil then
		return nil
	end
	return Objects.nearest_of({ Minecart.OBJECT }, me)
end

function Minecart.open(cart: Loc?, walk: boolean?): boolean
	if Minecart.is_open() then
		return true
	end
	if not Toplevel.escape_clear() then
		return false
	end
	local target = cart or Minecart.nearest()
	if target == nil then
		Log.log("Minecart", "no minecart around")
		return false
	end
	local picked: boolean
	if walk ~= false then
		picked = Objects.approach(target, Minecart.OPTION)
	else
		picked = Objects.interact(target, Minecart.OPTION)
	end
	if not picked then
		local uptext = Minimenu.uptext()
		if uptext == nil or not string.find(string.lower(uptext), "minecart", 1, true) then
			return false
		end
		if not Minimenu.select(Minecart.OPTION) then
			return false
		end
	end
	if not Minecart.wait_open() then
		return false
	end
	Random.sleep(Minecart.SETTLE_MS[1], Minecart.SETTLE_MS[2])
	return true
end

return Minecart
