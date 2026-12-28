--!strict
local Bankmain = require("@volcren/bankmain")
local ChatOptions = require("@volcren/chat_options")
local Chatbox = require("@volcren/chatbox")
local EquipmentLayout = require("@volcren/equipment_layout")
local Handoff = require("@volcren/handoff")
local Host = require("@volcren/host")
local House = require("@volcren/house")
local Inventory = require("@volcren/inventory")
local InventoryLayout = require("@volcren/inventory_layout")
local Item = require("@volcren/item")
local LayoutItem = require("@volcren/layout_item")
local Log = require("@volcren/log")
local Npcs = require("@volcren/npcs")
local Objects = require("@volcren/objects")
local Runepouch = require("@volcren/runepouch")
local Stats = require("@volcren/stats")
local Transports = require("@volcren/transports")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")
local Wornitems = require("@volcren/wornitems")

local Repair = {}

export type Piece = { id: number, name: string, repaired: string, broken: boolean, cost: number }
export type Repairer = { name: string, x: number, y: number, plane: number }
type Target = { npc: Repairer?, tile: Host.NavTile }
type Repaired = { [number]: { id: number, count: number } }
type Counts = { [number]: number }

Repair.STAND = "Armour repair stand"
Repair.STAND_KIND = "armour_stand"
Repair.NPCS = {
	{ name = "Bob", x = 3231, y = 3203, plane = 0 },
	{ name = "Dunstan", x = 2919, y = 3574, plane = 0 },
	{ name = "Tindel Marchant", x = 2676, y = 3152, plane = 0 },
} :: { Repairer }
Repair.BROTHERS = { "ahrim's", "dharok's", "guthan's", "karil's", "torag's", "verac's" }
Repair.BARROWS_COSTS = {
	{ cost = 60000, words = { "helm", "hood", "coif" } },
	{ cost = 90000, words = { "platebody", "brassard", "robetop", "leathertop" } },
	{ cost = 80000, words = { "platelegs", "plateskirt", "chainskirt", "robeskirt", "leatherskirt" } },
}
Repair.WEAPON_COST = 100000
Repair.MOON_COST = 1500000
Repair.FARE_COINS = 10000
Repair.COINS = "Coins"
Repair.USE = "Use"
Repair.ANSWERS = { "Repair all", "Repair" }
Repair.REFUSALS = { "Cancel" }
Repair.NO_MONEY = "no money for gear repairs"
Repair.NO_ROOM = "no inventory space for gear repairs"
Repair.NEAR = 4
Repair.USE_NEAR = 2
Repair.ROOM_TRIES = 3
Repair.REPAIR_TRIES = 3
Repair.DIALOGUE_TIMEOUT_MS = 8000
Repair.REPAIRED_TIMEOUT_MS = 6000
Repair.POLL_MS = 100

local function barrows_cost(name: string): number
	for _, kind in ipairs(Repair.BARROWS_COSTS) do
		for _, word in ipairs(kind.words) do
			if string.find(name, word, 1, true) then
				return kind.cost
			end
		end
	end
	return Repair.WEAPON_COST
end

local function is_barrows(name: string): boolean
	for _, brother in ipairs(Repair.BROTHERS) do
		if string.find(name, brother, 1, true) then
			return true
		end
	end
	return false
end

function Repair.piece(id: number): Piece?
	local name = Item.name(id)
	if name == nil then
		return nil
	end
	local moon = string.match(name, "^(%a+ Moon .+) %(broken%)$")
	if moon then
		return { id = id, name = name, repaired = moon, broken = true, cost = Repair.MOON_COST }
	end
	local base, left = string.match(name, "^(.+) (%d+)$")
	if base == nil or left == nil or not is_barrows(string.lower(name)) then
		return nil
	end
	local charge = tonumber(left) :: number
	local worst = math.min(1, (125 - charge) / 100)
	return {
		id = id,
		name = name,
		repaired = base,
		broken = charge == 0,
		cost = math.ceil(barrows_cost(string.lower(name)) * worst),
	}
end

local function is_stackable(id: number): boolean
	local known = Host.item_stackable({ id })
	return known ~= nil and known[1] == true
end

local function pieces_of(items: { any }?, broken_only: boolean): { Piece }
	local pieces: { Piece } = {}
	for _, item in ipairs(items or {}) do
		local piece = if item.id > 0 and item.quantity > 0 then Repair.piece(item.id) else nil
		if piece and (piece.broken or not broken_only) and not is_stackable(item.id) then
			for _ = 1, item.quantity do
				table.insert(pieces, piece)
			end
		end
	end
	return pieces
end

local function worn_items(): { Host.ItemSlot }
	return Host.item_container(Wornitems.CONTAINER) or {}
end

function Repair.broken(): { Piece }
	local pieces = pieces_of(Inventory.items(), true)
	for _, piece in ipairs(pieces_of(worn_items(), true)) do
		table.insert(pieces, piece)
	end
	return pieces
end

local function cost_of(pieces: { Piece }, at_stand: boolean): number
	local share = 1
	if at_stand then
		local level = math.min(Stats.level("Smithing") or 1, Stats.real_level("Smithing") or 1)
		share = 1 - level / 200
	end
	local total = 0
	for _, piece in ipairs(pieces) do
		total += math.ceil(piece.cost * share)
	end
	return total
end

local function everything_owned(): Counts
	local counts: Counts = {}
	local function add(items: { any }?)
		for _, item in ipairs(items or {}) do
			if item.id > 0 and item.quantity > 0 then
				counts[item.id] = (counts[item.id] or 0) + item.quantity
			end
		end
	end
	add(Inventory.items() :: any)
	add(worn_items() :: any)
	add(Bankmain.items() :: any)
	if Runepouch.held() then
		add(Runepouch.runes() :: any)
	end
	return counts
end

local function nearest_npc(home: Host.NavTile, held: Counts?): Target?
	local tiles: { Host.NavTile } = {}
	for _, npc in ipairs(Repair.NPCS) do
		table.insert(tiles, { x = npc.x, y = npc.y, plane = npc.plane })
	end
	local here = Walker.here()
	if here == nil then
		return nil
	end
	local there = Transports.costs(here, tiles :: { any }, { held = held })
	local best: Target?, best_ticks = nil, math.huge
	for i, npc in ipairs(Repair.NPCS) do
		local ticks = there[i]
		if ticks < best_ticks then
			ticks += Transports.costs(tiles[i], { home }, { held = held })[1]
		end
		if ticks < best_ticks then
			best = { npc = npc, tile = tiles[i] } :: Target
			best_ticks = ticks
		end
	end
	return best
end

local function choose_target(home: Host.NavTile): Target?
	local held = everything_owned()
	if House.seen(Repair.STAND_KIND) then
		if Transports.choose(home, House.TILE, { held = held }) then
			return { npc = nil, tile = House.TILE }
		end
		Log.log("Repair", "no way to the house from here, going to an NPC instead")
	end
	return nearest_npc(home, held)
end

local function is_note(id: number): boolean
	local known = Host.item_stackable({ id, id - 1 })
	return known ~= nil and known[1] == true and known[2] == false and Item.name(id) == Item.name(id - 1)
end

local function keeps(id: number): boolean
	local name = Item.name(id)
	return Repair.piece(id) ~= nil
		or name == Repair.COINS
		or (name ~= nil and table.find(Runepouch.POUCHES, name) ~= nil)
		or is_note(id)
end

local function make_room(needed: number)
	local copies: Counts = {}
	local ids: { number } = {}
	for _, item in ipairs(Inventory.items() or {}) do
		if item.id > 0 and not keeps(item.id) then
			if copies[item.id] == nil then
				table.insert(ids, item.id)
			end
			copies[item.id] = (copies[item.id] or 0) + 1
		end
	end
	table.sort(ids, function(a: number, b: number): boolean
		return if copies[a] ~= copies[b] then copies[a] > copies[b] else a < b
	end)
	for _, id in ipairs(ids) do
		if (Inventory.free_slots() or 0) >= needed then
			return
		end
		Bankmain.deposit(id)
	end
end

local function new_slots(items: { Transports.Withdrawal }): number
	local slots = 0
	for _, item in ipairs(items) do
		if not is_stackable(item.id) then
			slots += item.quantity
		elseif not Inventory.contains(item.id) then
			slots += 1
		end
	end
	return slots
end

local function pack(
	home: Host.NavTile,
	target: Target,
	banked: { Piece },
	worn: number,
	coins: number
): (string?, boolean)
	local items: { Transports.Withdrawal } = {}
	for _ = 1, Repair.ROOM_TRIES do
		local planned, why = Transports.withdrawals(home, { target.tile, home } :: { any })
		if planned == nil then
			return `couldn't plan the trip: {why}`, false
		end
		items = planned
		local needed = new_slots(items) + #banked + worn + (if Inventory.contains(Repair.COINS) then 0 else 1)
		if (Inventory.free_slots() or 0) >= needed then
			break
		end
		make_room(needed)
		if (Inventory.free_slots() or 0) < needed then
			return `{Repair.NO_ROOM}: couldn't free {needed} inventory slots`, true
		end
	end
	for _, item in ipairs(items) do
		if Item.name(item.id) ~= Repair.COINS and not Bankmain.withdraw(item.id, item.quantity, false) then
			return `couldn't withdraw {Item.name(item.id) or item.id}`, false
		end
	end
	local counts: Counts = {}
	for _, piece in ipairs(banked) do
		counts[piece.id] = (counts[piece.id] or 0) + 1
	end
	for id, count in pairs(counts) do
		if not Bankmain.withdraw(id, count, false) then
			return `couldn't withdraw {Item.name(id) or id}`, false
		end
	end
	local short = coins - (Inventory.count_ex(Repair.COINS) or 0)
	if short > 0 and not Bankmain.withdraw(Repair.COINS, short, false) then
		return "couldn't withdraw the coins", false
	end
	return nil, false
end

local function take_off_broken(): boolean
	for _, item in ipairs(worn_items()) do
		local piece = if item.id > 0 then Repair.piece(item.id) else nil
		if piece and piece.broken then
			local off = Wornitems.remove(item.slot)
				and Widgets.wait_within(function(): boolean
					return not Wornitems.is_wearing(item.id)
				end, EquipmentLayout.EQUIP_TIMEOUT_MS, Repair.POLL_MS)
			if not off then
				return false
			end
		end
	end
	return true
end

local function enter_house(): boolean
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

local function walk_to(tile: Host.NavTile): boolean
	local options: Walker.WalkOptions = { near = Repair.NEAR, plane = tile.plane }
	local ok, reached = pcall(Walker.walk, { x = tile.x, y = tile.y }, options)
	if not ok then
		Log.log("Repair", tostring(reached))
	end
	return ok and reached == true
end

local function walk_up(tile: Host.Tile): boolean
	local here = Walker.position()
	if here and Walker.distance(here, tile) <= Repair.USE_NEAR then
		return true
	end
	return Walker.walk({ x = tile.x, y = tile.y }, { near = Repair.USE_NEAR, transports = false })
end

local function use_on(target: Target, piece: number): boolean
	local npc = target.npc
	if npc == nil then
		local stand = House.reach(Repair.STAND)
		return stand ~= nil
			and walk_up({ x = stand.x, y = stand.y })
			and Inventory.select(piece)
			and Objects.approach(stand, Repair.USE)
	end
	local here = Walker.position()
	local found = if here then Npcs.nearest(npc.name, here) else nil
	return found ~= nil
		and walk_up({ x = math.floor(found.x), y = math.floor(found.y) })
		and Inventory.select(piece)
		and Npcs.approach(found, Repair.USE)
end

local function option_of(texts: { string }): string?
	for _, text in ipairs(texts) do
		for _, option in ipairs(ChatOptions.get() or {}) do
			if string.sub(option.text, 1, #text) == text then
				return option.text
			end
		end
	end
	return nil
end

local function price_in(text: string?): number?
	local digits = string.match(text or "", "([%d,]+) coins") or string.match(text or "", "([%d,]+) gp")
	return if digits then tonumber((string.gsub(digits, ",", ""))) else nil
end

local function wait_options(): boolean
	return Widgets.wait_within(function(): boolean
		if option_of(Repair.ANSWERS) then
			return true
		end
		if ChatOptions.contains_continue() then
			ChatOptions.continue_chat()
		end
		return false
	end, Repair.DIALOGUE_TIMEOUT_MS, Repair.POLL_MS)
end

local function held_pieces(): { Piece }
	return pieces_of(Inventory.items(), false)
end

local function note_repairs(before: { Piece }, had: Counts, repaired: Repaired)
	local left: Counts = {}
	for _, piece in ipairs(held_pieces()) do
		left[piece.id] = (left[piece.id] or 0) + 1
	end
	for _, piece in ipairs(before) do
		if (left[piece.id] or 0) > 0 then
			left[piece.id] -= 1
			continue
		end
		for _, item in ipairs(Inventory.items() or {}) do
			if item.name == piece.repaired and (Inventory.count(item.id) or 0) > (had[item.id] or 0) then
				local entry = repaired[piece.id] or { id = item.id, count = 0 }
				entry.count += 1
				repaired[piece.id] = entry
				break
			end
		end
	end
end

local function repair_held(target: Target, repaired: Repaired): (string?, boolean)
	for attempt = 1, Repair.REPAIR_TRIES do
		local before = held_pieces()
		local had: Counts = {}
		for _, item in ipairs(Inventory.items() or {}) do
			if item.id > 0 then
				had[item.id] = Inventory.count(item.id) or 0
			end
		end
		local first: Piece? = nil
		for _, piece in ipairs(before) do
			if piece.broken then
				first = piece
				break
			end
		end
		if first == nil then
			return nil, false
		end
		if not (use_on(target, first.id) and wait_options()) then
			Log.log("Repair", `no repair offer on attempt {attempt}, the chatbox shows: {Chatbox.text() or "nothing"}`)
			Inventory.deselect()
			continue
		end
		local option = option_of(Repair.ANSWERS) :: string
		local price = price_in(option) or price_in(Chatbox.text())
		local coins = Inventory.count_ex(Repair.COINS) or 0
		if price == nil or price > coins then
			local no = option_of(Repair.REFUSALS)
			if no then
				ChatOptions.select(no)
			end
			if price == nil then
				return `couldn't read the price in "{option}"`, false
			end
			return `{Repair.NO_MONEY}: it costs {price} coins and {coins} are held`, true
		end
		Log.log("Repair", `paying {price} coins: {option}`)
		if ChatOptions.select(option) then
			Widgets.wait_within(function(): boolean
				if ChatOptions.contains_continue() then
					ChatOptions.continue_chat()
				end
				return #held_pieces() < #before
			end, Repair.REPAIRED_TIMEOUT_MS, Repair.POLL_MS)
		end
		note_repairs(before, had, repaired)
	end
	for _, piece in ipairs(held_pieces()) do
		if piece.broken then
			return `{piece.name} is still broken after {Repair.REPAIR_TRIES} tries`, false
		end
	end
	return nil, false
end

local function repair_at(target: Target, home: Host.NavTile, repaired: Repaired): (string?, boolean)
	if target.npc == nil then
		local inside = enter_house()
		if inside then
			House.survey()
		end
		if not inside or not House.seen(Repair.STAND_KIND) then
			Log.log("Repair", if inside then "this house has no repair stand" else "couldn't get into the house")
			local npc = nearest_npc(home)
			if npc == nil then
				return "no repair stand and no way to an NPC that repairs", false
			end
			return repair_at(npc, home, repaired)
		end
	elseif not walk_to(target.tile) then
		return `couldn't get to {target.npc.name}`, false
	end
	return repair_held(target, repaired)
end

local function swap_repaired(slots: { any }, repaired: Repaired)
	for _, slot in ipairs(slots) do
		local entry = if slot.id then repaired[slot.id] else nil
		if entry and entry.count > 0 then
			entry.count -= 1
			slot.id = entry.id
			slot.ids = { entry.id }
			slot.name = Item.name(entry.id) or slot.name
		end
	end
end

local function owned(item: LayoutItem.Wanted): number
	local items = LayoutItem.items(item)
	return (Bankmain.count_ex(items) or 0) + (Inventory.count_ex(items) or 0)
end

local function with_fewer_charges(slot: InventoryLayout.Slot)
	local top = tonumber(string.match(slot.name, "%((%d+)%)$"))
	if top == nil then
		return
	end
	local doses: { number } = {}
	for dose = top, 1, -1 do
		table.insert(doses, dose)
	end
	slot.doses = doses
end

local function fit_to_supplies(layout: InventoryLayout.Layout)
	local slots: { InventoryLayout.Slot } = {}
	local used: Counts = {}
	for _, slot in ipairs(layout.slots) do
		local taken = used[slot.id] or 0
		used[slot.id] = taken + 1
		if slot.stackable then
			slot.min = math.min(slot.min, owned(slot))
		elseif owned(slot) <= taken then
			with_fewer_charges(slot)
		end
		if owned(slot) > (if slot.stackable then 0 else taken) then
			table.insert(slots, slot)
		else
			Log.log("Repair", `{slot.name} was used up on the way and isn't in the bank`)
		end
	end
	layout.slots = slots
	local pouch = layout.pouch
	if pouch == nil then
		return
	end
	local held: Counts = {}
	for _, rune in ipairs(Runepouch.runes() or {}) do
		held[rune.id] = rune.quantity
	end
	local runes: { InventoryLayout.Rune } = {}
	for _, rune in ipairs(pouch) do
		rune.min = math.min(rune.min, owned(rune) + (held[rune.id] or 0))
		if rune.min > 0 then
			rune.max = rune.min
			table.insert(runes, rune)
		end
	end
	layout.pouch = runes
end

local function leave_off_broken(equipment: EquipmentLayout.Layout)
	for _, slot in ipairs(equipment.slots) do
		local id = slot.id
		local piece = if id then Repair.piece(id) else nil
		if piece and piece.broken then
			slot.mode = "any"
			if not Wornitems.is_wearing(piece.id) then
				Log.log("Repair", `{piece.name} is still broken and can't be worn, so it goes to the bank`)
			end
		end
	end
end

local function restore(inventory: InventoryLayout.Layout, equipment: EquipmentLayout.Layout): string?
	if not Bankmain.open() then
		return "couldn't open the bank to put everything back"
	end
	leave_off_broken(equipment)
	if EquipmentLayout.matches(equipment) ~= true then
		if not EquipmentLayout.prepare(equipment) then
			return "couldn't put the equipment back on"
		end
		if not Bankmain.open() then
			return "couldn't open the bank to put everything back"
		end
	end
	fit_to_supplies(inventory)
	if not InventoryLayout.withdraw(inventory) then
		local short = InventoryLayout.short_of(inventory) or {}
		return `couldn't put the inventory back: {if #short > 0
			then table.concat(short, ", ")
			else "a withdrawal failed"}`
	end
	if not Bankmain.close() then
		return "couldn't close the bank"
	end
	if not InventoryLayout.reorder(inventory) then
		return "couldn't put the inventory back in order"
	end
	return nil
end

function Repair.run(): (boolean, string?)
	local settled, unsettled = Handoff.settle()
	if not settled then
		return false, unsettled
	end
	local inventory = InventoryLayout.from_client("Before the repair")
	local equipment = EquipmentLayout.from_client("Before the repair")
	if inventory == nil or equipment == nil then
		return false, "couldn't read the inventory and worn items"
	end
	if not Bankmain.open() then
		return false, "couldn't open a bank"
	end
	local home = Walker.here()
	if home == nil then
		return false, "couldn't read the position"
	end
	local worn = pieces_of(worn_items(), true)
	local banked = pieces_of(Bankmain.items(), true)
	local pieces = held_pieces()
	local broken = #worn + #banked
	for _, piece in ipairs(pieces) do
		broken += if piece.broken then 1 else 0
	end
	if broken == 0 then
		return true, nil
	end
	for _, list in { worn, banked } do
		table.move(list, 1, #list, #pieces + 1, pieces)
	end
	local target = choose_target(home)
	if target == nil then
		return false, "no way to a repair stand or an NPC that repairs"
	end
	local cost = cost_of(pieces, target.npc == nil)
	local coins = (Inventory.count_ex(Repair.COINS) or 0) + (Bankmain.count_ex(Repair.COINS) or 0)
	if coins < cost then
		error(`{Repair.NO_MONEY}: {broken} broken pieces cost {cost} coins and the account has {coins}`, 0)
	end
	Log.log(
		"Repair",
		`{broken} broken pieces, about {cost} coins at {if target.npc then target.npc.name else "the house's stand"}`
	)
	local repaired: Repaired = {}
	local bring = math.min(coins, cost_of(pieces, false) + Repair.FARE_COINS)
	local failure: string?, fatal: boolean = pack(home, target, banked, #worn, bring)
	if failure == nil then
		if not Bankmain.close() or not take_off_broken() then
			failure = "couldn't take off the broken pieces"
		else
			failure, fatal = repair_at(target, home, repaired)
		end
	end
	if not walk_to(home) then
		return false, `{if failure then `{failure}, and ` else ""}couldn't get back to the bank at {home.x}, {home.y}`
	end
	swap_repaired(equipment.slots, repaired)
	swap_repaired(inventory.slots, repaired)
	local unrestored = restore(inventory, equipment)
	if fatal then
		error(failure, 0)
	end
	local why: string? = if failure ~= nil then failure else unrestored
	return why == nil, why
end

return Repair
