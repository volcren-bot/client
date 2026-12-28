--!strict
local Bankmain = require("@volcren/bankmain")
local EquipmentLayout = require("@volcren/equipment_layout")
local Host = require("@volcren/host")
local Inventory = require("@volcren/inventory")
local InventoryLayout = require("@volcren/inventory_layout")
local Item = require("@volcren/item")
local LayoutItem = require("@volcren/layout_item")
local Log = require("@volcren/log")
local Runepouch = require("@volcren/runepouch")

local Snapshot = {}

export type Snapshot = { inventory: InventoryLayout.Layout, equipment: EquipmentLayout.Layout }
export type Changed = { [number]: { id: number, count: number } }
type Counts = { [number]: number }

Snapshot.COINS = "Coins"

function Snapshot.take(name: string): Snapshot?
	local inventory = InventoryLayout.from_client(name)
	local equipment = EquipmentLayout.from_client(name)
	if inventory == nil or equipment == nil then
		return nil
	end
	return { inventory = inventory, equipment = equipment }
end

local function is_note(id: number): boolean
	local known = Host.item_stackable({ id, id - 1 })
	return known ~= nil and known[1] == true and known[2] == false and Item.name(id) == Item.name(id - 1)
end

local function stays(id: number): boolean
	local name = Item.name(id)
	return name == Snapshot.COINS or (name ~= nil and table.find(Runepouch.POUCHES, name) ~= nil) or is_note(id)
end

function Snapshot.make_room(needed: number, keeps: (id: number) -> boolean)
	local copies: Counts = {}
	local ids: { number } = {}
	for _, item in ipairs(Inventory.items() or {}) do
		if item.id > 0 and not stays(item.id) and not keeps(item.id) then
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

local function swap_slots(slots: { any }, changed: Changed)
	for _, slot in ipairs(slots) do
		local entry = if slot.id then changed[slot.id] else nil
		if entry and entry.count > 0 then
			entry.count -= 1
			slot.id = entry.id
			slot.ids = { entry.id }
			slot.name = Item.name(entry.id) or slot.name
		end
	end
end

function Snapshot.swap(snapshot: Snapshot, changed: Changed)
	swap_slots(snapshot.equipment.slots, changed)
	swap_slots(snapshot.inventory.slots, changed)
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
			Log.log("Snapshot", `{slot.name} was used up on the way and isn't in the bank`)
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

function Snapshot.restore(snapshot: Snapshot): string?
	local inventory, equipment = snapshot.inventory, snapshot.equipment
	if not Bankmain.open() then
		return "couldn't open the bank to put everything back"
	end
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

return Snapshot
