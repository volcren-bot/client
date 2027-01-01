--!strict
local Host = require("@volcren/host")
local widget = Host.widget
local sleep = Host.sleep
local time = Host.time
type Widget = Host.Widget
type Npc = Host.Npc
local Bankmain = require("@volcren/bankmain")
local Biometrics = require("@volcren/biometrics")
local Chat = require("@volcren/chat")
local Inventory = require("@volcren/inventory")
local InventoryLayout = require("@volcren/inventory_layout")
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Mouse = require("@volcren/mouse")
local Npcs = require("@volcren/npcs")
local Random = require("@volcren/random")
local Toplevel = require("@volcren/toplevel")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Quetzal = {}

Quetzal.GROUP = 874
Quetzal.WHISTLE_GROUP = 949
Quetzal.MARKERS = 12
Quetzal.HERE = 13
Quetzal.CLOSE = 18
Quetzal.NPC = "Renu"
Quetzal.OPTION = "Travel"
Quetzal.WHISTLES = { 29271, 29273, 29275, 33120 }
Quetzal.WHISTLE_OPTION = "Signal"
Quetzal.INVENTORY = 93
Quetzal.LAST_OPTION = "Last-destination"
Quetzal.LAST_VARBIT = 9950
Quetzal.CHARGES_PATTERN = "^Your quetzal whistle has (%d+) charges? remaining"
Quetzal.EMPTY_MESSAGE = "Your whistle has no charges."
Quetzal.CHECK_OPTION = "Check"
Quetzal.BUILT_VARP = 4182

Quetzal.OPEN_TIMEOUT_MS = 3000
Quetzal.HOVER_TIMEOUT_MS = 800
Quetzal.CONFIRM_TIMEOUT_MS = 4000
Quetzal.CHECK_TIMEOUT_MS = 2400
Quetzal.POLL_MS = 50
Quetzal.SETTLE_MS = 150
Quetzal.OPEN_SETTLE_MS = { 250, 500 }

Quetzal.TRANSPORT = "Quetzal whistle"
Quetzal.CAPACITY = table.freeze({
	["Basic quetzal whistle"] = { max = 5, recharge_at = { 2, 2 }, chance = 0.4 },
	["Enhanced quetzal whistle"] = { max = 20, recharge_at = { 2, 5 }, chance = 1 },
	["Perfected quetzal whistle"] = { max = 50, recharge_at = { 5, 10 }, chance = 1 },
})
Quetzal.MEATS = table.freeze({
	{ name = "Raw dashing kebbit", charges = 3 },
	{ name = "Raw pyre fox", charges = 2 },
	{ name = "Raw kyatt", charges = 2 },
	{ name = "Raw sunlight antelope", charges = 3 },
	{ name = "Raw moonlight antelope", charges = 3 },
	{ name = "Raw graahk", charges = 2 },
	{ name = "Raw barb-tailed kebbit", charges = 1 },
	{ name = "Raw larupia", charges = 1 },
	{ name = "Quetzal feed", charges = 1 },
	{ name = "Raw wild kebbit", charges = 1 },
})
Quetzal.MEAT_NAMES = {} :: { [string]: boolean }
for _, meat in ipairs(Quetzal.MEATS) do
	Quetzal.MEAT_NAMES[meat.name] = true
end
table.freeze(Quetzal.MEAT_NAMES)
Quetzal.PITRI = { id = 13135, option = "Recharge-whistle", tile = { x = 1558, y = 3046, plane = 2 } }
Quetzal.GUILD_BANK = { x = 1544, y = 3040, plane = 0 }
Quetzal.GUILD_RADIUS = 40
Quetzal.LAND_TIMEOUT_MS = 12000
Quetzal.RECHARGE_SETTLE_MS = { 1200, 2000 }

export type Site =
	"Civitas illa Fortis"
	| "The Teomat"
	| "Sunset Coast"
	| "Hunter Guild"
	| "Cam Torum Entrance"
	| "Colossal Wyrm Remains"
	| "Outer Fortis"
	| "Fortis Colosseum"
	| "Aldarin"
	| "Quetzacalli Gorge"
	| "Salvager Overlook"
	| "Tal Teklan"
	| "Auburnvale"
	| "Kastori"

Quetzal.Site = table.freeze({
	CivitasillaFortis = "Civitas illa Fortis",
	TheTeomat = "The Teomat",
	SunsetCoast = "Sunset Coast",
	HunterGuild = "Hunter Guild",
	CamTorumEntrance = "Cam Torum Entrance",
	ColossalWyrmRemains = "Colossal Wyrm Remains",
	OuterFortis = "Outer Fortis",
	FortisColosseum = "Fortis Colosseum",
	Aldarin = "Aldarin",
	QuetzacalliGorge = "Quetzacalli Gorge",
	SalvagerOverlook = "Salvager Overlook",
	TalTeklan = "Tal Teklan",
	Auburnvale = "Auburnvale",
	Kastori = "Kastori",
}) :: {
	CivitasillaFortis: "Civitas illa Fortis",
	TheTeomat: "The Teomat",
	SunsetCoast: "Sunset Coast",
	HunterGuild: "Hunter Guild",
	CamTorumEntrance: "Cam Torum Entrance",
	ColossalWyrmRemains: "Colossal Wyrm Remains",
	OuterFortis: "Outer Fortis",
	FortisColosseum: "Fortis Colosseum",
	Aldarin: "Aldarin",
	QuetzacalliGorge: "Quetzacalli Gorge",
	SalvagerOverlook: "Salvager Overlook",
	TalTeklan: "Tal Teklan",
	Auburnvale: "Auburnvale",
	Kastori: "Kastori",
}

local SITE_ORDER: { Site } = {
	"Civitas illa Fortis",
	"The Teomat",
	"Sunset Coast",
	"Hunter Guild",
	"Cam Torum Entrance",
	"Colossal Wyrm Remains",
	"Outer Fortis",
	"Fortis Colosseum",
	"Aldarin",
	"Quetzacalli Gorge",
	"Salvager Overlook",
	"Tal Teklan",
	"Auburnvale",
	"Kastori",
}

Quetzal.BUILDABLE = table.freeze({
	"Cam Torum Entrance",
	"Colossal Wyrm Remains",
	"Outer Fortis",
	"Fortis Colosseum",
	"Salvager Overlook",
	"Kastori",
} :: { Site })

export type Marker = {
	index: number,
	area: Widget,
	here: boolean,
	built: boolean,
}

function Quetzal.is_built(name: string): boolean
	local site = Widgets.find_by_name(SITE_ORDER, name, function(s: Site): string?
		return s
	end)
	if site == nil then
		return false
	end
	if table.find(Quetzal.BUILDABLE, site) == nil then
		return true
	end
	local built = Host.varp(Quetzal.BUILT_VARP)
	return built ~= nil and bit32.btest(built, bit32.lshift(1, table.find(SITE_ORDER, site) :: number))
end

local tracked: { charges: number?, time: number, uid: number } = { charges = nil, time = -1, uid = -1 }

local function spend()
	if tracked.charges ~= nil then
		tracked.charges = math.max(tracked.charges - 1, 0)
	end
end

local function open_group(): number?
	local open = Toplevel.interfaces()
	if open == nil then
		return nil
	end
	for _, o in ipairs(open) do
		if o.group == Quetzal.GROUP then
			return Quetzal.GROUP
		end
	end
	for _, o in ipairs(open) do
		if o.group == Quetzal.WHISTLE_GROUP then
			return Quetzal.WHISTLE_GROUP
		end
	end
	return nil
end

function Quetzal.is_open(): boolean
	return open_group() ~= nil
end

function Quetzal.wait_open(timeout_ms: number?): boolean
	return Widgets.wait_for(Quetzal.is_open, timeout_ms or Quetzal.OPEN_TIMEOUT_MS, Quetzal.POLL_MS)
end

local known: { [number]: string } = {}

function Quetzal.markers(): { Marker }?
	local group = open_group()
	if group == nil then
		return nil
	end
	local children = Host.widget_children(group, Quetzal.MARKERS)
	if children == nil then
		return nil
	end
	local mark = widget(group, Quetzal.HERE)
	local found: { Marker } = {}
	local at: { [string]: Marker } = {}
	for _, child in ipairs(children) do
		if not child.hidden then
			local place = `{child.x},{child.y}`
			local under = at[place]
			if under ~= nil then
				under.built = false
			else
				if child.action ~= nil and child.action ~= "" then
					known[child.index] = child.action
				end
				local marker: Marker = {
					index = child.index,
					area = child,
					here = mark ~= nil and not mark.hidden and mark.x == child.x and mark.y == child.y,
					built = true,
				}
				at[place] = marker
				table.insert(found, marker)
			end
		end
	end
	return found
end

local function menu_name(): string?
	local entry = Minimenu.wait_entry({ "Cancel", "Close" }, Quetzal.HOVER_TIMEOUT_MS, Quetzal.POLL_MS)
	return entry and entry.option
end

function Quetzal.hover_name(marker: Marker): string?
	Mouse.move(marker.area)
	sleep(Quetzal.SETTLE_MS)
	return menu_name()
end

local function learn(marker: Marker): string?
	for _ = 1, 2 do
		local name = Quetzal.hover_name(marker)
		if name == nil then
			return nil
		end
		local taken = false
		for index, other in pairs(known) do
			if other == name and index ~= marker.index then
				taken = true
				break
			end
		end
		if not taken then
			known[marker.index] = name
			return name
		end
		sleep(Quetzal.SETTLE_MS)
	end
	return nil
end

function Quetzal.names(): { [number]: string }?
	local markers = Quetzal.markers()
	if markers == nil then
		return nil
	end
	local names: { [number]: string } = {}
	for _, marker in ipairs(markers) do
		local name = known[marker.index] or learn(marker)
		if name ~= nil then
			names[marker.index] = name
		end
		if known[marker.index] == nil then
			Random.sleep(40, 160)
		end
	end
	return names
end

function Quetzal.find(name: string): Marker?
	local markers = Quetzal.markers()
	if markers == nil then
		return nil
	end
	local wanted = string.lower(name)
	local loose: Marker? = nil
	local loose_count = 0
	local function check(marker: Marker, have: string): Marker?
		have = string.lower(have)
		if have == wanted then
			return marker
		elseif string.find(have, wanted, 1, true) or string.find(wanted, have, 1, true) then
			loose = marker
			loose_count += 1
		end
		return nil
	end
	local unread: { Marker } = {}
	for _, marker in ipairs(markers) do
		local have = known[marker.index]
		if have == nil then
			table.insert(unread, marker)
		else
			local exact = check(marker, have)
			if exact then
				return exact
			end
		end
	end
	if loose_count == 0 or #unread > 0 then
		for _, marker in ipairs(unread) do
			local have = learn(marker)
			if have ~= nil then
				local exact = check(marker, have)
				if exact then
					return exact
				end
			end
			Random.sleep(40, 160)
		end
	end
	return if loose_count == 1 then loose else nil
end

local function gone(): boolean
	return Widgets.wait_for(function()
		return not Quetzal.is_open()
	end, Quetzal.CONFIRM_TIMEOUT_MS, Quetzal.POLL_MS)
end

function Quetzal.select(site: Site): boolean
	local marker = Quetzal.find(site)
	if marker == nil then
		return false
	end
	local expected = known[marker.index]
	if not marker.built then
		Log.log("Quetzal", `{expected or site} has no landing site built`)
		return false
	end
	Mouse.move(marker.area)
	sleep(Quetzal.SETTLE_MS)
	if expected == nil or menu_name() ~= expected then
		return false
	end
	local whistle = open_group() == Quetzal.WHISTLE_GROUP
	Mouse.click()
	if gone() then
		if whistle then
			spend()
		end
		return true
	end
	Log.log("Quetzal", `clicking {expected} left the map open`)
	return false
end

function Quetzal.close_button(): Widget?
	local group = open_group()
	if group == nil then
		return nil
	end
	local w = widget(group, Quetzal.CLOSE)
	return if w == nil or w.hidden then nil else w
end

function Quetzal.close(key_probability: number?): boolean
	local group = open_group()
	if group == nil then
		return true
	end
	return Toplevel.close(
		group,
		Quetzal.close_button,
		if key_probability ~= nil and key_probability > 0 then key_probability else nil
	)
end

Quetzal.ASK_LIMIT = 6
Quetzal.ASK_RANGE = 12

function Quetzal.nearest(): Npc?
	local me = Walker.position()
	if me == nil then
		return nil
	end
	local all: { Npc } = Host.npcs() or {}
	local named: Npc? = nil
	local named_distance = math.huge
	local wanted = string.lower(Quetzal.NPC)
	for _, n in ipairs(all) do
		local d = Npcs.distance(n, me)
		if string.lower(Npcs.clean_name(n.name)) == wanted and d < named_distance then
			named, named_distance = n, d
		end
	end
	if named ~= nil then
		return named
	end
	type Candidate = { npc: Npc, distance: number }
	local candidates: { Candidate } = {}
	for _, n in ipairs(all) do
		local d = math.max(math.abs(n.x - me.x), math.abs(n.y - me.y))
		if Npcs.clean_name(n.name) == "" and d <= Quetzal.ASK_RANGE then
			table.insert(candidates, { npc = n, distance = d })
		end
	end
	table.sort(candidates, function(a: Candidate, b: Candidate)
		return a.distance < b.distance
	end)
	for i, c in ipairs(candidates) do
		if i > Quetzal.ASK_LIMIT then
			break
		end
		if Npcs.hover(c.npc) then
			for _, entry in ipairs(Minimenu.entries() or {}) do
				if
					entry.option == Quetzal.OPTION
					and Npcs.owns(c.npc, entry)
					and string.find(string.lower(entry.target), "renu", 1, true)
				then
					return c.npc
				end
			end
		end
	end
	return nil
end

local function find_renu(npc: Npc?): Npc?
	if not Toplevel.escape_clear() then
		return nil
	end
	local target = npc or Quetzal.nearest()
	if target == nil then
		Log.log("Quetzal", `no {Quetzal.NPC} around`)
	end
	return target
end

local function use(target: Npc, walk: boolean?, option: string): boolean
	if walk ~= false then
		return Npcs.approach(target, option)
	end
	return Npcs.interact(target, option)
end

function Quetzal.open(npc: Npc?, walk: boolean?): boolean
	if Quetzal.is_open() then
		return true
	end
	local target = find_renu(npc)
	if target == nil then
		return false
	end
	if not use(target, walk, Quetzal.OPTION) then
		local uptext = Minimenu.uptext()
		if uptext == nil or not string.find(string.lower(uptext), string.lower(Quetzal.NPC), 1, true) then
			return false
		end
		if not Minimenu.select(Quetzal.OPTION) then
			return false
		end
	end
	if not Quetzal.wait_open() then
		return false
	end
	Random.sleep(Quetzal.OPEN_SETTLE_MS[1], Quetzal.OPEN_SETTLE_MS[2])
	return true
end

function Quetzal.last_destination(): Site?
	return SITE_ORDER[Host.varbit(Quetzal.LAST_VARBIT) or 0]
end

function Quetzal.is_last(name: string): boolean
	local last = Quetzal.last_destination()
	if last == nil then
		return false
	end
	local have, wanted = string.lower(last), string.lower(name)
	return string.find(have, wanted, 1, true) ~= nil or string.find(wanted, have, 1, true) ~= nil
end

function Quetzal.fly_last(npc: Npc?, walk: boolean?): boolean
	local target = find_renu(npc)
	if target == nil then
		return false
	end
	return use(target, walk, Quetzal.LAST_OPTION)
end

function Quetzal.whistle_slot(): number?
	for _, item in ipairs(Host.item_container(Quetzal.INVENTORY) or {}) do
		if table.find(Quetzal.WHISTLES, item.id) ~= nil then
			return item.slot
		end
	end
	return nil
end

local function charges_of(text: string): number?
	if text == Quetzal.EMPTY_MESSAGE then
		return 0
	end
	return tonumber((string.match(text, Quetzal.CHARGES_PATTERN)))
end

local function track(): boolean
	local found = false
	for _, m in ipairs(Chat.messages({ Chat.MessageType.GAME }) or {}) do
		if m.time > tracked.time or (m.time == tracked.time and m.uid > tracked.uid) then
			tracked.time, tracked.uid = m.time, m.uid
			local count = charges_of(m.text)
			if count ~= nil then
				tracked.charges = count
				found = true
			end
		end
	end
	return found
end

local function check(): number?
	local slot = Quetzal.whistle_slot()
	if slot == nil then
		return nil
	end
	track()
	if not Inventory.interact_slot(slot, Quetzal.CHECK_OPTION) then
		return nil
	end
	local deadline = time() + Quetzal.CHECK_TIMEOUT_MS
	repeat
		if track() then
			return tracked.charges
		end
		sleep(Quetzal.POLL_MS)
	until time() >= deadline
	return nil
end

function Quetzal.charges(cached: boolean?): number?
	if not cached then
		return check()
	end
	track()
	if tracked.charges ~= nil then
		return tracked.charges
	end
	return check()
end

function Quetzal.set_charges(charges: number)
	track()
	local now = Host.unix_time() * 1000
	if now > tracked.time then
		tracked.time, tracked.uid = now, -1
	end
	tracked.charges = charges
end

function Quetzal.signal(): (boolean, string?)
	if Quetzal.is_open() then
		return true, nil
	end
	local slot = Quetzal.whistle_slot()
	if slot == nil then
		return false, "no whistle held"
	end
	if not Toplevel.escape_clear() then
		return false, "another interface is open"
	end
	if not Inventory.interact_slot(slot, Quetzal.WHISTLE_OPTION) then
		return false, `couldn't {Quetzal.WHISTLE_OPTION} the whistle`
	end
	if not Quetzal.wait_open() then
		return false, "the map didn't open (no charges?)"
	end
	Random.sleep(Quetzal.OPEN_SETTLE_MS[1], Quetzal.OPEN_SETTLE_MS[2])
	return true, nil
end

function Quetzal.signal_last(): boolean
	local slot = Quetzal.whistle_slot()
	if slot == nil or not Toplevel.escape_clear() then
		return false
	end
	if not Inventory.interact_slot(slot, Quetzal.LAST_OPTION) then
		return false
	end
	spend()
	return true
end

export type Capacity = { max: number, recharge_at: { number }, chance: number }

local recharge: { whistle: string?, at: number?, gave_up: boolean } = { whistle = nil, at = nil, gave_up = false }

local WALK: Walker.WalkOptions = { transports = { exclude = { [Quetzal.TRANSPORT] = true } } }

function Quetzal.whistle(): (string?, Capacity?)
	for _, item in ipairs(Inventory.items() or {}) do
		if table.find(Quetzal.WHISTLES, item.id) ~= nil then
			return item.name, (Quetzal.CAPACITY :: { [string]: Capacity })[item.name or ""]
		end
	end
	return nil, nil
end

local function recharge_point(whistle: string, capacity: Capacity): number
	if recharge.whistle ~= whistle or recharge.at == nil then
		local lo, hi = capacity.recharge_at[1], capacity.recharge_at[2]
		local at = if Random.chance(capacity.chance) then Biometrics.random_mode_integer(lo, lo, hi) else 1
		recharge.whistle, recharge.at = whistle, at
		Log.log("Quetzal", `The {whistle} recharges at {at} charges or fewer`)
	end
	return recharge.at :: number
end

function Quetzal.recharge_due(): boolean
	if recharge.gave_up then
		return false
	end
	local whistle, capacity = Quetzal.whistle()
	if whistle == nil or capacity == nil then
		return false
	end
	local charges = Quetzal.charges(true)
	return charges ~= nil and charges <= math.max(1, recharge_point(whistle, capacity))
end

local function unnoted_meat(): { [string]: number }
	local held: { [string]: number } = {}
	local items = Inventory.items() or {}
	local ids: { number } = {}
	for _, item in ipairs(items) do
		table.insert(ids, item.id)
	end
	local stackable = Host.item_stackable(ids) or {}
	for i, item in ipairs(items) do
		local name = (item.name or "") :: string
		if stackable[i] == false and Quetzal.MEAT_NAMES[name] then
			held[name] = (held[name] or 0) + 1
		end
	end
	return held
end

local function meat_charges(held: { [string]: number }): number
	local total = 0
	for _, meat in ipairs(Quetzal.MEATS) do
		total += (held[meat.name] or 0) * meat.charges
	end
	return total
end

type Picks = { { name: string, count: number } }

local function meat_picks(needed: number): Picks
	local stock: { [string]: number } = {}
	for _, meat in ipairs(Quetzal.MEATS) do
		stock[meat.name] = Bankmain.count_ex(meat.name) or 0
	end
	local picks: { [string]: number } = {}
	for _, meat in ipairs(Quetzal.MEATS) do
		local take = math.min(stock[meat.name], needed // meat.charges)
		picks[meat.name] = take
		needed -= take * meat.charges
	end
	for i = #Quetzal.MEATS, 1, -1 do
		local meat = Quetzal.MEATS[i]
		if needed <= 0 then
			break
		elseif stock[meat.name] > picks[meat.name] then
			picks[meat.name] += 1
			needed -= meat.charges
		end
	end
	local list: Picks = {}
	for _, meat in ipairs(Quetzal.MEATS) do
		if picks[meat.name] > 0 then
			table.insert(list, { name = meat.name, count = picks[meat.name] })
		end
	end
	return list
end

type Stash = { layout: InventoryLayout.Layout, runs: { { id: number, name: string, quantity: number } } }

local function stash_all_but_whistle(): Stash?
	local layout = InventoryLayout.from_client("before the whistle recharge")
	if layout == nil or not Bankmain.deposit_different(Quetzal.WHISTLES :: { number | string }) then
		return nil
	end
	local left: { [number]: number } = {}
	for _, item in ipairs(Inventory.items() or {}) do
		left[item.slot] = item.id
	end
	local stash: Stash = { layout = layout, runs = {} }
	for _, slot in ipairs(layout.slots) do
		if left[slot.slot] ~= slot.id then
			local last = stash.runs[#stash.runs]
			local amount = if slot.stackable then slot.min else 1
			if last and last.id == slot.id and not slot.stackable then
				last.quantity += 1
			else
				table.insert(stash.runs, { id = slot.id, name = slot.name, quantity = amount })
			end
		end
	end
	return stash
end

local function take_meat(picks: Picks): (Stash?, string?)
	local slots = 0
	for _, pick in ipairs(picks) do
		slots += pick.count
	end
	local stash: Stash? = nil
	if slots > (Inventory.free_slots() or 0) then
		stash = stash_all_but_whistle()
		if stash == nil then
			return nil, "couldn't make room for the meat"
		end
		Log.log("Quetzal", `Deposited {#stash.runs} slots and stacks to make room for the meat`)
	end
	for _, pick in ipairs(picks) do
		if Bankmain.withdraw(pick.name, pick.count, false) then
			Log.log("Quetzal", `Withdrew {pick.count} {pick.name}`)
		end
	end
	return stash, nil
end

function Quetzal.at_guild(): boolean
	local me = Walker.position()
	return me ~= nil and Walker.distance(me, Quetzal.PITRI.tile) <= Quetzal.GUILD_RADIUS
end

local function fly_to_guild(): boolean
	if Quetzal.at_guild() then
		return true
	end
	if (Quetzal.charges(true) or 0) < 1 then
		return false
	end
	local opened, why = Quetzal.signal()
	if not opened then
		Log.log("Quetzal", `Couldn't fly to the Hunter Guild: {why or "the map didn't open"}`)
		return false
	end
	if not Quetzal.select(Quetzal.Site.HunterGuild) then
		Quetzal.close()
		return false
	end
	return Widgets.wait_within(Quetzal.at_guild, Quetzal.LAND_TIMEOUT_MS, Quetzal.POLL_MS)
end

local function walk_to(tile: Host.NavTile, what: string): (boolean, string?)
	local options = table.clone(WALK)
	options.near, options.plane = 3, tile.plane
	local ok, walked = pcall(Walker.walk, tile, options)
	if not ok then
		return false, tostring(walked)
	end
	return walked, if walked then nil else `couldn't walk to {what}`
end

local function feed_pitri(max: number): (boolean, string?)
	local me = Walker.position()
	local pitri = if me then Npcs.nearest(Quetzal.PITRI.id, me) else nil
	if pitri == nil then
		return false, "Soar Leader Pitri isn't here"
	end
	local before = Quetzal.charges(true) or 0
	local held = meat_charges(unnoted_meat())
	if not Npcs.approach(pitri, Quetzal.PITRI.option) then
		return false, `couldn't {Quetzal.PITRI.option} with Soar Leader Pitri`
	end
	Random.sleep(Quetzal.RECHARGE_SETTLE_MS[1], Quetzal.RECHARGE_SETTLE_MS[2])
	local added = held - meat_charges(unnoted_meat())
	if added <= 0 then
		local checked = Quetzal.charges()
		return false, `Soar Leader Pitri took no meat; the whistle has {checked or "unknown"} charges`
	end
	local after = math.min(before + added, max)
	Quetzal.set_charges(after)
	Log.log("Quetzal", `Whistle recharged: {before} -> {after}`)
	return true, nil
end

local function restore(stash: Stash?, picks: Picks, at_guild: boolean)
	local held = unnoted_meat()
	local leftover: Picks = {}
	for _, pick in ipairs(picks) do
		local count = math.min(pick.count, held[pick.name] or 0)
		if count > 0 then
			table.insert(leftover, { name = pick.name, count = count })
		end
	end
	if stash == nil and #leftover == 0 then
		return
	end
	if at_guild then
		local walked, why = walk_to(Quetzal.GUILD_BANK, "the Hunter Guild's bank")
		if not walked then
			Log.log("Quetzal", why or "couldn't walk to the Hunter Guild's bank")
		end
	end
	if not Bankmain.open(nil, WALK) then
		error("Quetzal: couldn't open a bank to put the inventory back", 0)
	end
	for _, meat in ipairs(leftover) do
		Bankmain.deposit(meat.name, meat.count)
	end
	for _, item in ipairs(if stash then stash.runs else {}) do
		local unnoted = (Bankmain.count_ex(item.id) or 0) > 0
		local took = if unnoted
			then Bankmain.withdraw(item.id, item.quantity, false)
			else Bankmain.withdraw(item.name, item.quantity, true)
		if not took then
			error(`Quetzal: couldn't take back {item.quantity} {item.name} from the bank`, 0)
		end
	end
	Bankmain.close()
	if stash and not InventoryLayout.reorder(stash.layout) then
		Log.log("Quetzal", "Couldn't put every item back in its slot")
	end
end

local function charges_short(capacity: Capacity): number
	return capacity.max - (Quetzal.charges(true) or 0) - meat_charges(unnoted_meat())
end

function Quetzal.recharge(): (boolean, string?)
	local whistle, capacity = Quetzal.whistle()
	if whistle == nil or capacity == nil then
		return false, "no whistle that takes charges is held"
	end
	Log.log("Quetzal", `Recharging the {whistle}`)
	local stash: Stash? = nil
	local picks: Picks = {}
	if charges_short(capacity) > 0 then
		if Bankmain.nearest() == nil and fly_to_guild() then
			local walked, why = walk_to(Quetzal.GUILD_BANK, "the Hunter Guild's bank")
			if not walked then
				return false, why
			end
		end
		if not Bankmain.open(nil, WALK) then
			return false, "couldn't open a bank"
		end
		picks = meat_picks(charges_short(capacity))
		local why: string? = nil
		if #picks > 0 then
			stash, why = take_meat(picks)
		end
		Bankmain.close()
		if why then
			return false, why
		end
	end
	if next(unnoted_meat()) == nil then
		recharge.gave_up = true
		Log.log("Quetzal", "No meat or quetzal feed in the bank, not recharging again this run")
		return false, "no meat or quetzal feed"
	end
	fly_to_guild()
	local walked, why = walk_to(Quetzal.PITRI.tile, "Soar Leader Pitri")
	local fed = false
	if walked then
		fed, why = feed_pitri(capacity.max)
	end
	recharge.at = nil
	restore(stash, picks, walked)
	return fed, why
end

return Quetzal
