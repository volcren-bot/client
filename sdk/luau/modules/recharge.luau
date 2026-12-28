--!strict
local Bankmain = require("@volcren/bankmain")
local Chat = require("@volcren/chat")
local ChatOptions = require("@volcren/chat_options")
local EquipmentLayout = require("@volcren/equipment_layout")
local Handoff = require("@volcren/handoff")
local Host = require("@volcren/host")
local Inventory = require("@volcren/inventory")
local Item = require("@volcren/item")
local Log = require("@volcren/log")
local Random = require("@volcren/random")
local Snapshot = require("@volcren/snapshot")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")
local Wornitems = require("@volcren/wornitems")

local Recharge = {}

export type Darts = { name: string?, count: number }
export type Piece = { id: number, name: string, worn: boolean, charges: number, darts: Darts? }
export type Material = { name: string, count: number }
export type Starter = { item: string, materials: { Material }, option: string? }
type Counts = { [number]: number }

local ETHER: { Material } = { { name = "Revenant ether", count = 1000 } }
local SCALES: { Material } = { { name = "Zulrah's scales", count = 1 } }
local SHARD: { Material } = { { name = "Crystal shard", count = 1 } }
local SPLINTER: { Material } = { { name = "Sunfire splinters", count = 1 } }

local NO_DARTS: Darts = { name = nil, count = 0 }

Recharge.below = 250
Recharge.to = 2500
Recharge.items = nil :: { number | string }?
Recharge.SKIPPED = { "Amulet of blood fury" } :: { number | string }
Recharge.PARAM = 2257
Recharge.CHECK = "Check"
Recharge.MOST_DARTS = 16383
Recharge.DARTS = {
	"Dragon dart",
	"Amethyst dart",
	"Rune dart",
	"Adamant dart",
	"Mithril dart",
	"Black dart",
	"Steel dart",
	"Iron dart",
	"Bronze dart",
}
Recharge.CONFIGURE = "Configure-Charges"
Recharge.QUERY = "How many"
Recharge.CHARGED_MESSAGE = "The banker charges your"
Recharge.SHORT_MESSAGE = "did not have enough resources to charge"
Recharge.NO_SUPPLIES = "no supplies to recharge"
Recharge.NO_ROOM = "no inventory space to recharge"
Recharge.UNCHARGED = { "^uncharged ", " %(uncharged%)$", " %(empty%)$", " %(inactive%)$", " %(inert%)$", " %(a?u%)$" }
Recharge.STARTERS = {
	{
		item = "uncharged toxic trident",
		materials = {
			{ name = "Zulrah's scales", count = 1 },
			{ name = "Death rune", count = 1 },
			{ name = "Chaos rune", count = 1 },
			{ name = "Fire rune", count = 5 },
		},
	},
	{
		item = "uncharged trident",
		materials = {
			{ name = "Death rune", count = 1 },
			{ name = "Chaos rune", count = 1 },
			{ name = "Fire rune", count = 5 },
			{ name = "Coins", count = 10 },
		},
	},
	{ item = "sanguinesti staff", materials = { { name = "Blood rune", count = 2 } }, option = "Charge" },
	{ item = "eye of ayak", materials = { { name = "Demon tear", count = 1 } } },
	{
		item = "eye of ayak",
		materials = { { name = "Death rune", count = 2 }, { name = "Chaos rune", count = 1 } },
	},
	{
		item = "warped sceptre",
		materials = { { name = "Chaos rune", count = 2 }, { name = "Earth rune", count = 5 } },
		option = "Charge",
	},
	{
		item = "tumeken's shadow",
		materials = { { name = "Soul rune", count = 2 }, { name = "Chaos rune", count = 5 } },
		option = "Charge",
	},
	{ item = "tome of fire", materials = { { name = "Burnt page", count = 1 } } },
	{ item = "tome of water", materials = { { name = "Soaked page", count = 1 } } },
	{ item = "tome of earth", materials = { { name = "Soiled page", count = 1 } } },
	{ item = "toxic blowpipe", materials = SCALES },
	{ item = "blazing blowpipe", materials = SCALES },
	{ item = "toxic staff", materials = SCALES },
	{ item = "serpentine helm", materials = SCALES },
	{ item = "tanzanite helm", materials = SCALES },
	{ item = "magma helm", materials = SCALES },
	{ item = "venator bow", materials = { { name = "Ancient essence", count = 1 } } },
	{ item = "craw's bow", materials = ETHER },
	{ item = "webweaver bow", materials = ETHER },
	{ item = "viggora's chainmace", materials = ETHER },
	{ item = "ursine chainmace", materials = ETHER },
	{ item = "thammaron's sceptre", materials = ETHER },
	{ item = "accursed sceptre", materials = ETHER },
	{ item = "arclight", materials = { { name = "Ancient shard", count = 1 } } },
	{ item = "crystal ", materials = SHARD },
	{ item = "bow of faerdhinen", materials = SHARD },
	{ item = "blade of saeldor", materials = SHARD },
	{ item = "bryophyta's staff", materials = { { name = "Nature rune", count = 1 } } },
	{ item = "tonalztics of ralos", materials = SPLINTER, option = "Charge" },
	{ item = "dizana's quiver", materials = SPLINTER },
	{ item = "xeric's talisman", materials = { { name = "Lizardman fang", count = 1 } } },
	{ item = "celestial ring", materials = { { name = "Stardust", count = 1 } }, option = "Charge" },
	{ item = "celestial signet", materials = { { name = "Stardust", count = 1 } }, option = "Charge" },
} :: { Starter }
Recharge.CHECK_TIMEOUT_MS = 3000
Recharge.QUERY_TIMEOUT_MS = 5000
Recharge.CHARGE_TIMEOUT_MS = 8000
Recharge.POLL_MS = 100

local limits: Counts = {}

function Recharge.chargeable(id: number): boolean
	local params = Host.item_params({ id })
	local found = if params then params[1] else nil
	return found ~= nil and found[Recharge.PARAM] ~= nil
end

function Recharge.starters(id: number): { Starter }
	local name = string.lower(Item.name(id) or "")
	local uncharged = false
	for _, pattern in ipairs(Recharge.UNCHARGED) do
		uncharged = uncharged or string.find(name, pattern) ~= nil
	end
	local found: { Starter } = {}
	if uncharged and not Recharge.chargeable(id) then
		for _, starter in ipairs(Recharge.STARTERS) do
			if string.find(name, starter.item, 1, true) then
				table.insert(found, starter)
			end
		end
	end
	return found
end

function Recharge.parse(text: string): number?
	if string.find(text, "no charges", 1, true) then
		return 0
	end
	local digits = string.match(text, "([%d,]+) charge")
		or string.match(text, "([%d,]+) %a+ charge")
		or string.match(text, "Scales: ([%d,]+)")
	return if digits then tonumber((string.gsub(digits, ",", ""))) else nil
end

function Recharge.darts(text: string): Darts?
	if string.find(text, "Darts: None", 1, true) then
		return NO_DARTS
	end
	local name, digits = string.match(text, "Darts: (.-) x ([%d,]+)")
	local count = if digits then tonumber((string.gsub(digits, ",", ""))) else nil
	return if name and count then { name = name, count = count } else nil
end

local function last_uid(): number
	local last = Chat.last_message()
	return if last then last.uid else -1
end

function Recharge.charges(slot: number, worn: boolean?): (number?, Darts?)
	local since = last_uid()
	local clicked = if worn
		then Wornitems.interact_slot(slot, Recharge.CHECK)
		else Inventory.interact_slot(slot, Recharge.CHECK)
	if not clicked then
		return nil, nil
	end
	local count: number?, darts: Darts? = nil, nil
	Widgets.wait_within(function(): boolean
		for _, message in ipairs(Chat.new_messages(since, { Chat.MessageType.GAME }) or {}) do
			count = Recharge.parse(message.text) or count
			darts = Recharge.darts(message.text) or darts
		end
		return count ~= nil
	end, Recharge.CHECK_TIMEOUT_MS, Recharge.POLL_MS)
	return count, darts
end

local function wanted(id: number, name: string?): boolean
	if Item.matches(Item.matcher(Recharge.SKIPPED), id, name) then
		return false
	end
	local items = Recharge.items
	return items == nil or Item.matches(Item.matcher(items), id, name)
end

local function is_low(id: number, charges: number): boolean
	return charges < math.min(Recharge.below, limits[id] or math.huge)
end

function Recharge.low(): { Piece }
	local low: { Piece } = {}
	if not Toplevel.escape_clear() then
		return low
	end
	local function add(items: { Host.ItemSlot }, worn: boolean)
		for _, item in ipairs(items) do
			local name = if item.id > 0 and item.quantity > 0 then Item.name(item.id) else nil
			if name == nil or not wanted(item.id, name) then
				continue
			end
			local charges: number?, darts: Darts? = nil, nil
			if Recharge.chargeable(item.id) then
				charges, darts = Recharge.charges(item.slot, worn)
				if charges == nil then
					Log.log("Recharge", `couldn't read the charges of {name}`)
				end
			elseif #Recharge.starters(item.id) > 0 then
				charges = 0
				if string.find(string.lower(name), "blowpipe", 1, true) then
					darts = NO_DARTS
				end
			end
			local few_darts = darts ~= nil and darts.count < math.min(Recharge.below, Recharge.MOST_DARTS)
			if charges and (few_darts or is_low(item.id, charges)) then
				table.insert(low, { id = item.id, name = name, worn = worn, charges = charges, darts = darts })
			end
		end
	end
	add(Host.item_container(Wornitems.CONTAINER) or {}, true)
	add((Inventory.items() or {}) :: any, false)
	return low
end

local function counts(): Counts
	local held: Counts = {}
	for _, item in ipairs(Inventory.items() or {}) do
		if item.id > 0 then
			held[item.id] = Inventory.count(item.id) or 0
		end
	end
	return held
end

local function gained(before: Counts, matches: (id: number) -> boolean): number?
	for id, count in pairs(counts()) do
		if count > (before[id] or 0) and matches(id) then
			return id
		end
	end
	return nil
end

local function take_off(pieces: { Piece }): boolean
	for _, piece in ipairs(pieces) do
		local slot = if piece.worn then Wornitems.index_of(piece.id) else nil
		if slot then
			local off = Wornitems.remove(slot)
				and Widgets.wait_within(function(): boolean
					return not Wornitems.is_wearing(piece.id)
				end, EquipmentLayout.EQUIP_TIMEOUT_MS, Recharge.POLL_MS)
			if not off then
				return false
			end
		end
	end
	return true
end

local function affordable(starters: { Starter }): Starter?
	for _, starter in ipairs(starters) do
		local enough = true
		for _, material in ipairs(starter.materials) do
			local owned = (Inventory.count_ex(material.name) or 0) + (Bankmain.count_ex(material.name) or 0)
			enough = enough and owned >= material.count
		end
		if enough then
			return starter
		end
	end
	return nil
end

local function use_starter(starter: Starter, id: number): boolean
	local slot = Inventory.index_of(id)
	if slot == nil then
		return false
	end
	if starter.option then
		return Inventory.interact_slot(slot, starter.option)
	end
	local material = Inventory.index_of(starter.materials[1].name)
	return material ~= nil and Inventory.combine_slots(material, slot)
end

local function start_charging(id: number): (number?, string?, boolean)
	local name = Item.name(id) or tostring(id)
	local starter = affordable(Recharge.starters(id))
	if starter == nil then
		return nil, `{Recharge.NO_SUPPLIES}: nothing in the bank to start charging {name}`, true
	end
	for _, material in ipairs(starter.materials) do
		local short = material.count - (Inventory.count_ex(material.name) or 0)
		if short > 0 and not Bankmain.withdraw(material.name, short, false) then
			return nil, `couldn't withdraw {material.name}`, false
		end
	end
	if not Bankmain.close() then
		return nil, "couldn't close the bank", false
	end
	local before = counts()
	if not use_starter(starter, id) then
		return nil, `couldn't start charging {name}`, false
	end
	local charged: number? = nil
	local answered = false
	Widgets.wait_within(function(): boolean
		charged = gained(before, Recharge.chargeable)
		if charged ~= nil then
			return true
		end
		if not answered and Chat.find_query(Recharge.QUERY) then
			answered = Chat.answer_query(Recharge.QUERY, "1", Recharge.QUERY_TIMEOUT_MS)
		elseif ChatOptions.contains("Yes") then
			ChatOptions.select("Yes")
		elseif ChatOptions.contains_continue() then
			ChatOptions.continue_chat()
		end
		return false
	end, Recharge.CHARGE_TIMEOUT_MS, Recharge.POLL_MS)
	if charged == nil then
		return nil, `{name} took no charge`, false
	end
	if ChatOptions.contains_continue() then
		ChatOptions.continue_chat()
	end
	if not Bankmain.open() then
		return nil, "couldn't open the bank again", false
	end
	return charged, nil, false
end

local function set_target(id: number): string?
	local name = Item.name(id) or tostring(id)
	local slot: number? = nil
	for _, item in ipairs(Bankmain.items() or {}) do
		if item.id == id and item.quantity > 0 then
			slot = item.slot
			break
		end
	end
	if slot == nil or not Bankmain.show_slot(slot) then
		return `couldn't find {name} in the bank`
	end
	if
		not Bankmain.interact_slot(slot, Recharge.CONFIGURE)
		or not Chat.wait_query(Recharge.QUERY, Recharge.QUERY_TIMEOUT_MS)
	then
		return `the bank didn't ask how many charges {name} should have`
	end
	local most = string.match(Chat.query() or "", "%- ([%d,]+)%)")
	local limit = if most then tonumber((string.gsub(most, ",", ""))) else nil
	if limit == nil then
		return `couldn't read the most charges {name} takes`
	end
	limits[id] = limit
	local target = math.min(math.max(Recharge.to, Recharge.below), limit)
	if not Chat.answer_query(Recharge.QUERY, tostring(target), Recharge.QUERY_TIMEOUT_MS) then
		return `couldn't enter {target} charges for {name}`
	end
	local closed = Widgets.wait_within(function(): boolean
		return Chat.query() == nil
	end, Recharge.QUERY_TIMEOUT_MS, Recharge.POLL_MS)
	Random.sleep(600, 1200)
	return if closed then nil else `the bank didn't take {target} charges for {name}`
end

local function charge_at_bank(id: number): (number?, string?, boolean)
	local name = Item.name(id) or tostring(id)
	if not Bankmain.deposit(id, 1) then
		return nil, `couldn't deposit {name}`, false
	end
	local why = set_target(id)
	if why then
		return nil, why, false
	end
	local before, since = counts(), last_uid()
	if not Bankmain.withdraw(id, 1, false) then
		return nil, `couldn't withdraw {name}`, false
	end
	local charged: number?, short = nil, false
	Widgets.wait_within(function(): boolean
		charged = gained(before, function(held: number): boolean
			return Item.name(held) ~= nil and not (Host.item_stackable({ held }) or {})[1]
		end)
		for _, message in ipairs(Chat.new_messages(since, { Chat.MessageType.GAME }) or {}) do
			if string.find(message.text, Recharge.SHORT_MESSAGE, 1, true) then
				short = true
				return charged ~= nil
			elseif string.find(message.text, Recharge.CHARGED_MESSAGE, 1, true) then
				Log.log("Recharge", message.text)
				return charged ~= nil
			end
		end
		return false
	end, Recharge.CHECK_TIMEOUT_MS, Recharge.POLL_MS)
	if charged == nil then
		return nil, `{name} didn't come back from the bank`, false
	end
	limits[charged] = limits[id]
	return charged, nil, short
end

local function best_darts(): string?
	local fallback: string? = nil
	for _, name in ipairs(Recharge.DARTS) do
		local stock = Bankmain.count_ex(name) or 0
		if stock > 0 and stock >= Recharge.below then
			return name
		elseif stock > 0 then
			fallback = fallback or name
		end
	end
	return fallback
end

local function load_darts(id: number, darts: Darts): (string?, boolean)
	local kind = darts.name or best_darts()
	if kind == nil then
		return `{Recharge.NO_SUPPLIES}: no darts in the bank for {Item.name(id) or id}`, true
	end
	local target = math.min(math.max(Recharge.to, Recharge.below), Recharge.MOST_DARTS)
	local stock = Bankmain.count_ex(kind) or 0
	local amount = math.min(target - darts.count, stock)
	if amount > 0 then
		if Inventory.contains(kind) and not Bankmain.deposit(kind) then
			return `couldn't deposit the held {kind}`, false
		end
		if not Bankmain.withdraw(kind, amount, false) then
			return `couldn't withdraw {kind}`, false
		end
		if not Bankmain.close() then
			return "couldn't close the bank", false
		end
		local dart, blowpipe = Inventory.index_of(kind), Inventory.index_of(id)
		local used = dart ~= nil
			and blowpipe ~= nil
			and Inventory.combine_slots(dart, blowpipe)
			and Widgets.wait_within(function(): boolean
				return not Inventory.contains(kind)
			end, Recharge.CHARGE_TIMEOUT_MS, Recharge.POLL_MS)
		if not used then
			return `couldn't load {kind}`, false
		end
		Log.log("Recharge", `loaded {amount} {kind}`)
	end
	local loaded = darts.count + math.max(amount, 0)
	if loaded < Recharge.below and loaded < target then
		return `{Recharge.NO_SUPPLIES}: {Item.name(id) or id} is left with {loaded} {kind}`, true
	end
	return nil, false
end

local function note_change(changed: Snapshot.Changed, from: number, to: number)
	if from ~= to then
		local entry = changed[from] or { id = to, count = 0 }
		entry.count += 1
		changed[from] = entry
	end
end

local function charge_all(low: { Piece }, changed: Snapshot.Changed): (string?, boolean)
	local ids: { [number]: boolean } = {}
	local materials, worn, darts = 0, 0, 0
	for _, piece in ipairs(low) do
		ids[piece.id] = true
		worn += if piece.worn then 1 else 0
		darts = math.max(darts, if piece.darts then 1 else 0)
		for _, starter in ipairs(Recharge.starters(piece.id)) do
			materials = math.max(materials, #starter.materials)
		end
	end
	local needed = worn + math.max(materials, darts)
	Snapshot.make_room(needed, function(id: number): boolean
		return ids[id] == true
	end)
	if (Inventory.free_slots() or 0) < needed then
		return `{Recharge.NO_ROOM}: couldn't free {needed} inventory slots`, true
	end
	if worn > 0 and not (Bankmain.close() and take_off(low) and Bankmain.open()) then
		return "couldn't take off the items to recharge", false
	end
	local short: { number } = {}
	for _, piece in ipairs(low) do
		local id = piece.id
		if not Bankmain.open() then
			return "couldn't open the bank again", false
		end
		if not Recharge.chargeable(id) then
			local started, why, fatal = start_charging(id)
			if started == nil then
				return why, fatal
			end
			note_change(changed, id, started)
			id = started
		end
		local charged, why, ran_short = charge_at_bank(id)
		if charged == nil then
			return why, false
		end
		if charged ~= id then
			for _, entry in pairs(changed) do
				if entry.id == id then
					entry.id = charged
				end
			end
			if id == piece.id then
				note_change(changed, id, charged)
			end
		end
		if ran_short then
			table.insert(short, charged)
		end
		if piece.darts then
			local unloaded, no_darts = load_darts(charged, piece.darts)
			if unloaded then
				return unloaded, no_darts
			end
		end
	end
	if #short == 0 then
		return nil, false
	end
	if not Bankmain.close() then
		return "couldn't close the bank", false
	end
	for _, id in ipairs(short) do
		local name = Item.name(id) or tostring(id)
		local slot = Inventory.index_of(id)
		local charges = if slot then Recharge.charges(slot) else nil
		if charges == nil then
			return `couldn't read the charges of {name}`, false
		end
		Log.log("Recharge", `the bank ran out of supplies for {name}, it has {charges} charges`)
		if is_low(id, charges) then
			return `{Recharge.NO_SUPPLIES}: {name} is left with {charges} charges`, true
		end
	end
	return nil, false
end

function Recharge.run(low: { Piece }?): (boolean, string?)
	local settled, unsettled = Handoff.settle()
	if not settled then
		return false, unsettled
	end
	local pieces = low or Recharge.low()
	if #pieces == 0 then
		return true, nil
	end
	local snapshot = Snapshot.take("Before the recharge")
	if snapshot == nil then
		return false, "couldn't read the inventory and worn items"
	end
	if not Bankmain.open() then
		return false, "couldn't open a bank"
	end
	for _, piece in ipairs(pieces) do
		local darts = if piece.darts then ` and {piece.darts.count} {piece.darts.name or "darts"}` else ""
		Log.log("Recharge", `{piece.name} has {piece.charges} charges{darts}`)
	end
	local changed: Snapshot.Changed = {}
	local failure, fatal = charge_all(pieces, changed)
	Snapshot.swap(snapshot, changed)
	local unrestored = Snapshot.restore(snapshot)
	if fatal then
		error(failure, 0)
	end
	local why: string? = if failure ~= nil then failure else unrestored
	return why == nil, why
end

return Recharge
