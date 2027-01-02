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

local Spirittree = {}

Spirittree.TITLE_TEXT = "Spirit Tree Locations"
Spirittree.CANCEL = "Cancel"
Spirittree.OBJECT = "Spirit tree"
Spirittree.OPTION = "Travel"
Spirittree.SPIRITUAL = "Spiritual Fairy Tree"
Spirittree.SPIRITUAL_OPTION = "Tree"

Spirittree.KEY_CHANCE = 0.5

Spirittree.OPEN_TIMEOUT_MS = 3000
Spirittree.CONFIRM_TIMEOUT_MS = 4000
Spirittree.POLL_MS = 50
Spirittree.SETTLE_MS = { 250, 500 }

export type Place =
	"Tree Gnome Village"
	| "Gnome Stronghold"
	| "Battlefield of Khazard"
	| "Grand Exchange"
	| "Feldip Hills"
	| "Prifddinas"
	| "Port Sarim"
	| "Etceteria"
	| "Brimhaven"
	| "Hosidius"
	| "Farming Guild"
	| "Your house (Rimmington)"
	| "Poison Waste"
	| "Laguna Aurorae"

Spirittree.Place = table.freeze({
	TreeGnomeVillage = "Tree Gnome Village",
	GnomeStronghold = "Gnome Stronghold",
	BattlefieldOfKhazard = "Battlefield of Khazard",
	GrandExchange = "Grand Exchange",
	FeldipHills = "Feldip Hills",
	Prifddinas = "Prifddinas",
	PortSarim = "Port Sarim",
	Etceteria = "Etceteria",
	Brimhaven = "Brimhaven",
	Hosidius = "Hosidius",
	FarmingGuild = "Farming Guild",
	YourHouse = "Your house (Rimmington)",
	PoisonWaste = "Poison Waste",
	LagunaAurorae = "Laguna Aurorae",
}) :: {
	TreeGnomeVillage: "Tree Gnome Village",
	GnomeStronghold: "Gnome Stronghold",
	BattlefieldOfKhazard: "Battlefield of Khazard",
	GrandExchange: "Grand Exchange",
	FeldipHills: "Feldip Hills",
	Prifddinas: "Prifddinas",
	PortSarim: "Port Sarim",
	Etceteria: "Etceteria",
	Brimhaven: "Brimhaven",
	Hosidius: "Hosidius",
	FarmingGuild: "Farming Guild",
	YourHouse: "Your house (Rimmington)",
	PoisonWaste: "Poison Waste",
	LagunaAurorae: "Laguna Aurorae",
}

export type Destination = ListMenu.Destination

local menu = ListMenu.new(function(title: string): boolean
	return title == Spirittree.TITLE_TEXT
end, Spirittree.CANCEL)

Spirittree.is_open = menu.is_open
Spirittree.destinations = menu.destinations
Spirittree.names = menu.names
Spirittree.find = menu.find
Spirittree.key_code = ListMenu.key_code
Spirittree.close_button = menu.close_button
Spirittree.close = menu.close

function Spirittree.wait_open(timeout_ms: number?): boolean
	return Widgets.wait_for(Spirittree.is_open, timeout_ms or Spirittree.OPEN_TIMEOUT_MS, Spirittree.POLL_MS)
end

function Spirittree.select(place: Place, key_probability: number?): string?
	return ListMenu.select(menu, place, {
		tag = "Spirittree",
		key_chance = Spirittree.KEY_CHANCE,
		key_probability = key_probability,
		timeout_ms = Spirittree.CONFIRM_TIMEOUT_MS,
	})
end

function Spirittree.nearest(): Loc?
	local me = Walker.position()
	if me == nil then
		return nil
	end
	return Objects.nearest_of({ Spirittree.OBJECT, Spirittree.SPIRITUAL }, me)
end

function Spirittree.open(tree: Loc?, walk: boolean?): boolean
	if Spirittree.is_open() then
		return true
	end
	if not Toplevel.escape_clear() then
		return false
	end
	local target = tree or Spirittree.nearest()
	if target == nil then
		Log.log("Spirittree", "no spirit tree around")
		return false
	end
	local option = if target.name == Spirittree.SPIRITUAL then Spirittree.SPIRITUAL_OPTION else Spirittree.OPTION
	local picked: boolean
	if walk ~= false then
		picked = Objects.approach(target, option)
	else
		picked = Objects.interact(target, option)
	end
	if not picked then
		local uptext = Minimenu.uptext()
		if uptext == nil or not string.find(string.lower(uptext), "spirit", 1, true) then
			return false
		end
		if not Minimenu.select(option) then
			return false
		end
	end
	if not Spirittree.wait_open() then
		return false
	end
	Random.sleep(Spirittree.SETTLE_MS[1], Spirittree.SETTLE_MS[2])
	return true
end

return Spirittree
