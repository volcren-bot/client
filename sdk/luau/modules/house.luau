--!strict
local Host = require("@volcren/host")
local locs = Host.locs
type Loc = Host.Loc
local Log = require("@volcren/log")
local Objects = require("@volcren/objects")
local Player = require("@volcren/player")
local Widgets = require("@volcren/widgets")

local House = {}

local CONFIG_STRUCTS = { 2, 34 }

local function lib(path: string): any
	return (require :: any)(path)
end

House.TILE = { x = 1858, y = 7051, plane = 0 }
House.EXIT_PORTAL = 4525
House.EXIT_OPTION = "Enter"
House.STAIRS = "Staircase"
House.CLIMB_UP = "Climb-up"
House.CLIMB_DOWN = "Climb-down"
House.PLANES = 4
House.SIZE = 104
House.POLL_MS = 100
House.STAIRS_TIMEOUT_MS = 10000
House.LEAVE_TIMEOUT_MS = 15000
House.TELEPORT_TIMEOUT_MS = 10000
House.RESTORE_TIMEOUT_MS = 8000
House.LOCATION_VARBIT = 2187
House.LOCATIONS = {
	[1] = "Rimmington",
	[2] = "Taverley",
	[3] = "Pollnivneach",
	[4] = "Rellekka",
	[5] = "Brimhaven",
	[6] = "Yanille",
	[8] = "Hosidius",
	[9] = "Prifddinas",
	[13] = "Aldarin",
} :: { [number]: string }
House.NEXUS_SLOT_VARBITS = {
	6654,
	6655,
	6656,
	6657,
	6658,
	6659,
	6660,
	6661,
	6662,
	6663,
	6664,
	6665,
	6666,
	6667,
	6668,
	6554,
	6555,
	6556,
	10080,
	10081,
	10082,
	10083,
	10084,
	10085,
	10086,
	10087,
	10088,
	10089,
	10090,
	10091,
}
House.NEXUS_LEFT_CLICK_VARBIT = 6653
House.NEXUS_ENUM = 1377
House.NEXUS_NAME_PARAM = 660
House.NEXUS_ALTERNATES = {
	[1] = { key = 151, unlocked_by = 4480 },
	[4] = { key = 154, unlocked_by = 4477 },
	[6] = { key = 156, unlocked_by = 4460 },
} :: { [number]: { key: number, unlocked_by: number } }
House.BOX_VARBIT = 2308
export type BoxTier = "basic" | "fancy" | "ornate"
House.BOX_TIERS = { "basic", "fancy", "ornate" } :: { BoxTier }
House.BOX_PLACES = {
	basic = {
		"Emir's Arena",
		"Castle Wars",
		"Ferox Enclave",
		"Fortis Colosseum",
		"Burthorpe",
		"Barbarian Outpost",
		"Corporeal Beast",
		"Tears of Guthix",
		"Wintertodt Camp",
	},
	fancy = {
		"Warriors' Guild",
		"Champions' Guild",
		"Monastery",
		"Ranging Guild",
		"Fishing Guild",
		"Mining Guild",
		"Crafting Guild",
		"Cooking Guild",
		"Woodcutting Guild",
		"Farming Guild",
	},
	ornate = {
		"Miscellania",
		"Grand Exchange",
		"Falador Park",
		"Dondakan's Rock",
		"Edgeville",
		"Karamja",
		"Draynor Village",
		"Al Kharid",
	},
} :: { [BoxTier]: { string } }
House.MOUNTED_PLACES = {
	glory = { "Edgeville", "Karamja", "Draynor Village", "Al Kharid" },
	cape = { "Myths' Guild" },
	talisman = { "Lookout", "Glade", "Inferno", "Heart", "Honour" },
	digsite = { "Digsite", "Fossil Island", "Lithkren" },
} :: { [string]: { string } }
House.POOL_OPTION = "Drink"
House.POOL_RUN_BELOW = 80
House.POOLS = {
	{ name = "ornate", restores = { "special", "run", "prayer", "stats", "hitpoints", "poison" } },
	{ name = "trailblazer", restores = { "special", "run", "prayer", "stats", "hitpoints", "poison" } },
	{ name = "fancy", restores = { "special", "run", "prayer", "stats" } },
	{ name = "rejuvenation", restores = { "special", "run", "prayer" } },
	{ name = "revitalisation", restores = { "special", "run" } },
	{ name = "restoration", restores = { "special" } },
} :: { { name: string, restores: { string } } }
House.FURNITURE = {
	nexus = { "Portal Nexus" },
	box = { "Jewellery Box" },
	glory = { "Amulet of Glory" },
	cape = { "Mythical cape" },
	talisman = { "Xeric's Talisman" },
	digsite = { "Digsite Pendant" },
	fairy_ring = { "Fairy ring", "Spiritual Fairy Tree" },
	spirit_tree = { "Spirit tree", "Spiritual Fairy Tree" },
	pool = { "Pool of" },
	ancient_altar = { "Ancient Altar" },
	lunar_altar = { "Lunar Altar" },
	dark_altar = { "Dark Altar" },
	occult_altar = { "Altar of the Occult" },
	armour_stand = { "Armour repair stand" },
} :: { [string]: { string } }
House.SAVED_BOX_TIERS = { fancy = "fancy_box", ornate = "ornate_box" } :: { [BoxTier]: string }
House.SAVED = {
	"box",
	"glory",
	"cape",
	"talisman",
	"digsite",
	"fairy_ring",
	"spirit_tree",
	"pool",
	"ancient_altar",
	"lunar_altar",
	"dark_altar",
	"occult_altar",
	"armour_stand",
}

export type Furniture = "nexus" | "box" | "glory" | "cape" | "talisman" | "digsite"

export type NexusTeleport = {
	key: number,
	name: string,
	slot: number,
	alternate_of: string?,
}

local surveyed: { [string]: string }? = nil

local function floor_distance(loc: Loc, here: { x: number, y: number, plane: number }, plane: number): number
	return Objects.distance(loc, here) + (if plane == here.plane then 0 else House.SIZE)
end

local function scene_has_exit(): boolean
	for plane = 0, House.PLANES - 1 do
		for _, loc in ipairs(locs(plane) or {}) do
			if loc.id == House.EXIT_PORTAL then
				return true
			end
		end
	end
	return false
end

function House.inside(): boolean
	return Host.in_instance() == true and scene_has_exit()
end

function House.is_tile(tile: { x: number, y: number }): boolean
	return tile.x == House.TILE.x and tile.y == House.TILE.y
end

function House.location(): number?
	return Host.varbit(House.LOCATION_VARBIT)
end

local function named(name: string?, wanted: { string }): boolean
	if name == nil then
		return false
	end
	local lower = string.lower(name)
	for _, part in ipairs(wanted) do
		if string.find(lower, string.lower(part), 1, true) ~= nil then
			return true
		end
	end
	return false
end

function House.find(what: string | number | { string }): Loc?
	local here = Player.position()
	if here == nil then
		return nil
	end
	local function matches(loc: Loc): boolean
		if type(what) == "number" then
			return loc.id == what
		end
		return named(loc.name, if type(what) == "string" then { what } else what)
	end
	local best: Loc? = nil
	local best_distance = math.huge
	for plane = 0, House.PLANES - 1 do
		for _, loc in ipairs(locs(plane) or {}) do
			if loc.clickable and matches(loc) then
				local d = floor_distance(loc, here, plane)
				if d < best_distance then
					best, best_distance = loc, d
				end
			end
		end
	end
	return best
end

function House.go_to_floor(plane: number): boolean
	for _ = 1, House.PLANES do
		local here = Player.position()
		if here == nil then
			return false
		end
		if here.plane == plane then
			return true
		end
		local stairs = House.find(House.STAIRS)
		if stairs == nil or stairs.plane ~= here.plane then
			Log.log("House", `no stairs on floor {here.plane}`)
			return false
		end
		local option = if plane > here.plane then House.CLIMB_UP else House.CLIMB_DOWN
		if not Objects.approach(stairs, option) then
			return false
		end
		local climbed = Widgets.wait_for(function(): boolean
			return (Player.position() or here).plane ~= here.plane
		end, House.STAIRS_TIMEOUT_MS, House.POLL_MS)
		if not climbed then
			return false
		end
	end
	return false
end

function House.reach(what: string | number | { string }): Loc?
	local loc = House.find(what)
	if loc == nil then
		return nil
	end
	local here = Player.position()
	if here == nil then
		return nil
	end
	if here.plane == loc.plane then
		return loc
	end
	if not House.go_to_floor(loc.plane) then
		return nil
	end
	return House.find(what)
end

function House.survey()
	local found: { [string]: string } = {}
	for plane = 0, House.PLANES - 1 do
		for _, loc in ipairs(locs(plane) or {}) do
			if loc.clickable then
				for kind, names in pairs(House.FURNITURE) do
					if not found[kind] and named(loc.name, names) then
						found[kind] = loc.name :: string
					end
				end
			end
		end
	end
	surveyed = found
end

local function account_has_piece(kind: string): boolean?
	local account = Host.account_settings()
	if account == nil then
		return nil
	end
	return table.find(account.house, kind) ~= nil
end

function House.seen(kind: string): boolean?
	if surveyed ~= nil then
		return surveyed[kind] ~= nil
	end
	if table.find(House.SAVED, kind) == nil then
		return nil
	end
	return account_has_piece(kind)
end

function House.furniture(kind: string): string?
	return if surveyed then surveyed[kind] else nil
end

function House.same_place(a: string, b: string): boolean
	local function words(text: string): { string }
		local out = {}
		for word in string.gmatch(string.lower(text), "%S+") do
			table.insert(out, word)
		end
		return out
	end
	local function plain(word: string): string
		return (string.gsub(word, "[^%w]", ""))
	end
	local wa, wb = words(a), words(b)
	for i = 1, math.min(#wa, #wb) do
		local x, y = wa[i], wb[i]
		if plain(x) ~= plain(y) then
			local short, long = x, y
			if string.sub(y, -1) == "'" then
				short, long = y, x
			end
			local head = plain(short)
			if string.sub(short, -1) ~= "'" or #head < 3 or string.sub(plain(long), 1, #head) ~= head then
				return false
			end
		end
	end
	return true
end

function House.location_name(): string?
	local id = House.location()
	return if id then House.LOCATIONS[id] else nil
end

local nexus_names: { [number]: string }? = nil

local function struct_string(bytes: string, param: number): string?
	local i = 1
	while i <= #bytes do
		local op = string.byte(bytes, i)
		i += 1
		if op ~= 249 then
			return nil
		end
		local count = string.byte(bytes, i)
		i += 1
		for _ = 1, count do
			local is_string = string.byte(bytes, i) == 1
			local key = string.unpack(">I3", bytes, i + 1)
			i += 4
			if is_string then
				local stop = string.find(bytes, "\0", i, true)
				if stop == nil then
					return nil
				end
				if key == param then
					return string.sub(bytes, i, stop - 1)
				end
				i = stop + 1
			else
				i += 4
			end
		end
	end
	return nil
end

local function load_nexus_names(): { [number]: string }
	if nexus_names ~= nil then
		return nexus_names
	end
	local names: { [number]: string } = {}
	local list = Host.enum_def(House.NEXUS_ENUM)
	if list ~= nil then
		local wanted: { { number } } = {}
		for i, entry in ipairs(list.entries) do
			wanted[i] = { CONFIG_STRUCTS[2], entry.value :: number }
		end
		local files = Host.cache_files(CONFIG_STRUCTS[1], wanted) or {}
		for i, entry in ipairs(list.entries) do
			local bytes = files[i]
			local name = if type(bytes) == "string" then struct_string(bytes, House.NEXUS_NAME_PARAM) else nil
			if name ~= nil then
				names[entry.key] = name
			end
		end
	end
	if next(names) == nil then
		Log.log("House", "couldn't read the Nexus's teleport names")
	end
	nexus_names = names
	return names
end

function House.nexus_teleports(): { NexusTeleport }
	local names = load_nexus_names()
	local out: { NexusTeleport } = {}
	for slot, varbit in ipairs(House.NEXUS_SLOT_VARBITS) do
		local key = Host.varbit(varbit) or 0
		local name = names[key]
		if key > 0 and name ~= nil then
			table.insert(out, { key = key, name = name, slot = slot })
			local alt = House.NEXUS_ALTERNATES[key]
			if alt ~= nil and names[alt.key] ~= nil and (Host.varbit(alt.unlocked_by) or 0) > 0 then
				table.insert(out, { key = alt.key, name = names[alt.key], slot = slot, alternate_of = name })
			end
		end
	end
	return out
end

function House.nexus_teleport(name: string): NexusTeleport?
	local all = House.nexus_teleports()
	local wanted = string.lower(name)
	for _, t in ipairs(all) do
		if string.lower(t.name) == wanted then
			return t
		end
	end
	for _, t in ipairs(all) do
		if House.same_place(t.name, name) then
			return t
		end
	end
	return nil
end

function House.nexus_left_click(): string?
	local key = Host.varbit(House.NEXUS_LEFT_CLICK_VARBIT) or 0
	return if key > 0 then load_nexus_names()[key] else nil
end

function House.box_left_click(): string?
	local value = Host.varbit(House.BOX_VARBIT) or 0
	return if value > 0 then House.box_places("ornate")[value] else nil
end

local function saved_box_tier(): BoxTier?
	if not account_has_piece("box") then
		return nil
	end
	for _, tier in { "ornate", "fancy" } :: { BoxTier } do
		if account_has_piece(House.SAVED_BOX_TIERS[tier]) then
			return tier
		end
	end
	return "basic"
end

function House.box_tier(): BoxTier?
	local seen = House.furniture("box")
	if seen ~= nil then
		for _, tier in ipairs(House.BOX_TIERS) do
			if string.find(string.lower(seen), tier, 1, true) == 1 then
				return tier
			end
		end
	end
	if surveyed ~= nil and seen == nil then
		return nil
	end
	local from_account, left_click = saved_box_tier(), House.box_left_click()
	local biggest: BoxTier? = nil
	for _, tier in ipairs(House.BOX_TIERS) do
		local has_left_click = left_click ~= nil and table.find(House.BOX_PLACES[tier], left_click) ~= nil
		if tier == from_account or has_left_click then
			biggest = tier
		end
	end
	return biggest
end

function House.box_places(tier: BoxTier?): { string }
	local size = tier or House.box_tier()
	local out: { string } = {}
	for _, t in ipairs(House.BOX_TIERS) do
		if size == nil then
			break
		end
		for _, place in ipairs(House.BOX_PLACES[t]) do
			table.insert(out, place)
		end
		if t == size then
			break
		end
	end
	return out
end

local function listed(places: { string }, place: string): boolean
	for _, p in ipairs(places) do
		if House.same_place(p, place) then
			return true
		end
	end
	return false
end

function House.offers(place: string): { Furniture }
	local out: { Furniture } = {}
	if House.seen("nexus") ~= false and House.nexus_teleport(place) ~= nil then
		table.insert(out, "nexus" :: Furniture)
	end
	if listed(House.box_places(), place) then
		table.insert(out, "box" :: Furniture)
	end
	for _, kind in { "glory", "cape", "talisman", "digsite" } :: { Furniture } do
		if House.seen(kind) == true and listed(House.MOUNTED_PLACES[kind], place) then
			table.insert(out, kind)
		end
	end
	return out
end

function House.start_teleport(by: Furniture, place: string): (boolean, string?, boolean?)
	if not House.inside() then
		return false, "not in a house", false
	end
	if by == "nexus" or by == "box" then
		local module: any = lib(if by == "box" then "@volcren/jewellerybox" else "@volcren/nexus")
		local opened, why
		if by == "box" then
			local box = House.reach(House.FURNITURE.box)
			if box == nil then
				return false, "no jewellery box in this house", true
			end
			local left_click = House.box_left_click()
			if left_click ~= nil and House.same_place(left_click, place) and Objects.approach(box, left_click) then
				return true, nil, nil
			end
			opened, why = module.open(box)
		else
			opened, why = module.open()
		end
		if not opened then
			return false, why or "couldn't open it", House.find(House.FURNITURE[by]) == nil
		end
		local d = module.find(place)
		if d == nil then
			module.close()
			return false, `{place} isn't there`, true
		end
		local chosen = if by == "box" then module.select(d.name) ~= nil else module.select(d.name)
		if not chosen then
			module.close()
			return false, `{place} couldn't be chosen`, false
		end
		return true, nil, nil
	end
	return lib("@volcren/mounted").teleport(by, place)
end

function House.teleport(place: string): (boolean, string?)
	local options = House.offers(place)
	if #options == 0 then
		return false, `nothing in this house goes to {place}`
	end
	local here = Player.position()
	table.sort(options, function(a: Furniture, b: Furniture): boolean
		local la, lb = House.find(House.FURNITURE[a]), House.find(House.FURNITURE[b])
		local function d(loc: Loc?): number
			return if loc and here then floor_distance(loc, here, loc.plane) else math.huge
		end
		return d(la) < d(lb)
	end)
	local why: string? = nil
	for _, by in ipairs(options) do
		local started, reason = House.start_teleport(by, place)
		if started then
			if
				not Widgets.wait_for(function(): boolean
					return not House.inside()
				end, House.TELEPORT_TIMEOUT_MS, House.POLL_MS)
			then
				return false, `the {by} didn't take us to {place}`
			end
			return true, nil
		end
		why = reason
	end
	return false, why
end

function House.restore(): (boolean, string?)
	local pool = House.reach(House.FURNITURE.pool)
	if pool == nil then
		return false, "no pool in this house"
	end
	return Player.restore_with(function(): boolean
		return Objects.approach(pool, House.POOL_OPTION)
	end, House.RESTORE_TIMEOUT_MS)
end

function House.pool_restores(name: string): { string }
	local lower = string.lower(name)
	for _, pool in ipairs(House.POOLS) do
		if string.find(lower, pool.name, 1, true) ~= nil then
			return pool.restores
		end
	end
	return {}
end

local function drained(): boolean
	for _, skill in ipairs(Host.game_state().skills or {}) do
		if skill.name ~= "Hitpoints" and skill.name ~= "Prayer" and skill.level < skill.real_level then
			return true
		end
	end
	return false
end

local function lacking(effect: string): boolean
	if effect == "special" then
		return (Player.special_attack() or 100) < 100
	elseif effect == "run" then
		return (Player.run_energy() or 100) < House.POOL_RUN_BELOW
	elseif effect == "prayer" then
		local points, max = Player.prayer()
		return points ~= nil and max ~= nil and points < max
	elseif effect == "stats" then
		return drained()
	elseif effect == "hitpoints" then
		local hp, max = Player.hitpoints()
		return hp ~= nil and max ~= nil and hp < max
	elseif effect == "poison" then
		local state = Player.poison()
		return state == "poisoned" or state == "envenomed"
	end
	return false
end

function House.pool_needed(name: string): { string }
	local needed: { string } = {}
	for _, effect in ipairs(House.pool_restores(name)) do
		if lacking(effect) then
			table.insert(needed, effect)
		end
	end
	return needed
end

function House.refresh(): (boolean, string?)
	local pool = House.find(House.FURNITURE.pool)
	if pool == nil or pool.name == nil then
		return false, nil
	end
	local name = pool.name :: string
	local needed = House.pool_needed(name)
	if #needed == 0 then
		return false, nil
	end
	pool = House.reach(House.FURNITURE.pool)
	if pool == nil or not Objects.approach(pool, House.POOL_OPTION) then
		return false, "couldn't drink from the pool"
	end
	local restored = Widgets.wait_for(function(): boolean
		return #House.pool_needed(name) == 0
	end, House.RESTORE_TIMEOUT_MS, House.POLL_MS)
	if not restored then
		return false, `the pool didn't restore {table.concat(needed, ", ")}`
	end
	return true, nil
end

function House.enter(): boolean
	local Transports, Walker = lib("@volcren/transports"), lib("@volcren/walker")
	for _ = 1, Walker.TRANSPORT_HOPS do
		if House.inside() then
			return true
		end
		local here = Walker.here()
		if here == nil then
			return false
		end
		local used, failed = Transports.travel(here, House.TILE)
		if not used and not failed then
			break
		end
	end
	return House.inside()
end

function House.leave(): boolean
	local portal = House.reach(House.EXIT_PORTAL)
	if portal == nil or not Objects.approach(portal, House.EXIT_OPTION) then
		return false
	end
	return Widgets.wait_for(function(): boolean
		return Host.in_instance() ~= true
	end, House.LEAVE_TIMEOUT_MS, House.POLL_MS)
end

return House
