--!strict
local Host = require("@volcren/host")
type Widget = Host.Widget
type Loc = Host.Loc
local Biometrics = require("@volcren/biometrics")
local Keyboard = require("@volcren/keyboard")
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Mouse = require("@volcren/mouse")
local Objects = require("@volcren/objects")
local Player = require("@volcren/player")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")

local Jewellerybox = {}

Jewellerybox.GROUP = 590
Jewellerybox.FRAME = 1
Jewellerybox.CLOSE_INDEX = 11
Jewellerybox.FIRST_PANEL = 2
Jewellerybox.LAST_PANEL = 7
Jewellerybox.OBJECT = "jewellery box"
Jewellerybox.OPTION = "Teleport Menu"

Jewellerybox.KEY_CHANCE = 0.5

Jewellerybox.OPEN_TIMEOUT_MS = 3000
Jewellerybox.HOVER_TIMEOUT_MS = 800
Jewellerybox.CONFIRM_TIMEOUT_MS = 4000
Jewellerybox.POLL_MS = 50
Jewellerybox.HOVER_SETTLE_MS = 150
Jewellerybox.SETTLE_MS = { 250, 500 }

export type Place =
	"Emir's Arena"
	| "Castle Wars"
	| "Ferox Enclave"
	| "Fortis Colosseum"
	| "Burthorpe"
	| "Barbarian Outpost"
	| "Corporeal Beast"
	| "Tears of Guthix"
	| "Wintertodt Camp"
	| "Warriors' Guild"
	| "Champions' Guild"
	| "Monastery"
	| "Ranging Guild"
	| "Fishing Guild"
	| "Mining Guild"
	| "Crafting Guild"
	| "Cooking Guild"
	| "Woodcutting Guild"
	| "Farming Guild"
	| "Miscellania"
	| "Grand Exchange"
	| "Falador Park"
	| "Dondakan's Rock"
	| "Edgeville"
	| "Karamja"
	| "Draynor Village"
	| "Al Kharid"

Jewellerybox.Place = table.freeze({
	EmirsArena = "Emir's Arena",
	CastleWars = "Castle Wars",
	FeroxEnclave = "Ferox Enclave",
	FortisColosseum = "Fortis Colosseum",
	Burthorpe = "Burthorpe",
	BarbarianOutpost = "Barbarian Outpost",
	CorporealBeast = "Corporeal Beast",
	TearsofGuthix = "Tears of Guthix",
	WintertodtCamp = "Wintertodt Camp",
	WarriorsGuild = "Warriors' Guild",
	ChampionsGuild = "Champions' Guild",
	Monastery = "Monastery",
	RangingGuild = "Ranging Guild",
	FishingGuild = "Fishing Guild",
	MiningGuild = "Mining Guild",
	CraftingGuild = "Crafting Guild",
	CookingGuild = "Cooking Guild",
	WoodcuttingGuild = "Woodcutting Guild",
	FarmingGuild = "Farming Guild",
	Miscellania = "Miscellania",
	GrandExchange = "Grand Exchange",
	FaladorPark = "Falador Park",
	DondakansRock = "Dondakan's Rock",
	Edgeville = "Edgeville",
	Karamja = "Karamja",
	DraynorVillage = "Draynor Village",
	AlKharid = "Al Kharid",
}) :: {
	EmirsArena: "Emir's Arena",
	CastleWars: "Castle Wars",
	FeroxEnclave: "Ferox Enclave",
	FortisColosseum: "Fortis Colosseum",
	Burthorpe: "Burthorpe",
	BarbarianOutpost: "Barbarian Outpost",
	CorporealBeast: "Corporeal Beast",
	TearsofGuthix: "Tears of Guthix",
	WintertodtCamp: "Wintertodt Camp",
	WarriorsGuild: "Warriors' Guild",
	ChampionsGuild: "Champions' Guild",
	Monastery: "Monastery",
	RangingGuild: "Ranging Guild",
	FishingGuild: "Fishing Guild",
	MiningGuild: "Mining Guild",
	CraftingGuild: "Crafting Guild",
	CookingGuild: "Cooking Guild",
	WoodcuttingGuild: "Woodcutting Guild",
	FarmingGuild: "Farming Guild",
	Miscellania: "Miscellania",
	GrandExchange: "Grand Exchange",
	FaladorPark: "Falador Park",
	DondakansRock: "Dondakan's Rock",
	Edgeville: "Edgeville",
	Karamja: "Karamja",
	DraynorVillage: "Draynor Village",
	AlKharid: "Al Kharid",
}

export type Destination = {
	name: string,
	key: string,
	jewellery: string,
	available: boolean,
	area: Widget,
}

function Jewellerybox.is_open(): boolean
	return Toplevel.is_open(Jewellerybox.GROUP)
end

function Jewellerybox.wait_open(timeout_ms: number?): boolean
	return Widgets.wait_for(Jewellerybox.is_open, timeout_ms or Jewellerybox.OPEN_TIMEOUT_MS, Jewellerybox.POLL_MS)
end

function Jewellerybox.destinations(): { Destination }?
	if not Jewellerybox.is_open() then
		return nil
	end
	local found: { Destination } = {}
	for panel = Jewellerybox.FIRST_PANEL, Jewellerybox.LAST_PANEL do
		local title = ""
		local lines: { Widget } = {}
		for _, w in ipairs(Host.widget_children(Jewellerybox.GROUP, panel) or {}) do
			if w.kind == 4 and not w.hidden and w.text ~= nil then
				if w.action ~= nil and w.action ~= "" then
					table.insert(lines, w)
				else
					title = w.text :: string
				end
			end
		end
		for _, line in ipairs(lines) do
			local text = line.text :: string
			local key = string.match(text, "^<col=%x+>(%w):</col>")
			if key ~= nil then
				table.insert(found, {
					name = line.action :: string,
					key = key,
					jewellery = title,
					available = string.find(text, "<str>", 1, true) == nil,
					area = line,
				})
			end
		end
	end
	return found
end

function Jewellerybox.names(): { string }?
	local all = Jewellerybox.destinations()
	return if all then Widgets.names(all) else nil
end

function Jewellerybox.find(name: string): Destination?
	local all = Jewellerybox.destinations()
	if all == nil then
		return nil
	end
	return Widgets.find_by_name(all, name, function(d: Destination): string?
		return d.name
	end)
end

local function offers(name: string): boolean
	return Widgets.wait_for(function(): boolean
		local entry = Minimenu.first_entry({ "Cancel" })
		return entry ~= nil and entry.option == name
	end, Jewellerybox.HOVER_TIMEOUT_MS, Jewellerybox.POLL_MS)
end

function Jewellerybox.select(place: Place, key_probability: number?): string?
	local name: string = place
	local d = Jewellerybox.find(name)
	if d == nil then
		return nil
	end
	if not d.available then
		Log.log("Jewellerybox", `{d.name} is struck through`)
		return nil
	end
	local probability = if key_probability ~= nil and key_probability > 0
		then key_probability
		else Biometrics.random_double(Jewellerybox.KEY_CHANCE)
	if Random.chance(probability) then
		Keyboard.key_press(string.byte(string.upper(d.key)) :: number)
		if Widgets.wait_gone(Jewellerybox.is_open, Jewellerybox.CONFIRM_TIMEOUT_MS, Jewellerybox.POLL_MS) then
			return "key"
		end
		Log.log("Jewellerybox", `key {d.key} to {d.name} left the menu open`)
		local refreshed = Jewellerybox.find(name)
		if refreshed == nil then
			return nil
		end
		d = refreshed
	end
	Mouse.move(d.area)
	Host.sleep(Jewellerybox.HOVER_SETTLE_MS)
	if not offers(d.name) then
		Log.log("Jewellerybox", `the menu didn't offer {d.name}`)
		return nil
	end
	Mouse.click()
	if Widgets.wait_gone(Jewellerybox.is_open, Jewellerybox.CONFIRM_TIMEOUT_MS, Jewellerybox.POLL_MS) then
		return "click"
	end
	Log.log("Jewellerybox", `clicking {d.name} left the menu open`)
	return nil
end

function Jewellerybox.close_button(): Widget?
	return Widgets.shown_child(Jewellerybox.GROUP, Jewellerybox.FRAME, Jewellerybox.CLOSE_INDEX)
end

function Jewellerybox.close(key_probability: number?): boolean
	return Toplevel.close(Jewellerybox.GROUP, Jewellerybox.close_button, Toplevel.escape_chance(key_probability))
end

function Jewellerybox.nearest(): Loc?
	local me = Player.position()
	if me == nil then
		return nil
	end
	local best: Loc? = nil
	local best_distance = math.huge
	for _, loc in ipairs(Objects.find() or {}) do
		if loc.name ~= nil and string.find(string.lower(loc.name), Jewellerybox.OBJECT, 1, true) then
			local d = Objects.distance(loc, me)
			if d < best_distance then
				best, best_distance = loc, d
			end
		end
	end
	return best
end

function Jewellerybox.open(box: Loc?, walk: boolean?): (boolean, string?)
	if Jewellerybox.is_open() then
		return true, nil
	end
	if not Toplevel.escape_clear() then
		return false, "another interface is open"
	end
	local target = box or Jewellerybox.nearest()
	if target == nil then
		Log.log("Jewellerybox", "no jewellery box around")
		return false, "no jewellery box around"
	end
	local picked: boolean
	if walk ~= false then
		picked = Objects.approach(target, Jewellerybox.OPTION)
	else
		picked = Objects.interact(target, Jewellerybox.OPTION)
	end
	if not picked then
		return false, `couldn't use {Jewellerybox.OPTION} on the box`
	end
	if not Jewellerybox.wait_open() then
		return false, "the menu didn't open"
	end
	Random.sleep(Jewellerybox.SETTLE_MS[1], Jewellerybox.SETTLE_MS[2])
	return true, nil
end

return Jewellerybox
