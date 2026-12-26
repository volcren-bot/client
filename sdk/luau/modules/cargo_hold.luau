--!strict
local Host = require("@volcren/host")
type Widget = Host.Widget
type Loc = Host.Loc
local Interact = require("@volcren/interact")
local Inventory = require("@volcren/inventory")
local Log = require("@volcren/log")
local Objects = require("@volcren/objects")
local Player = require("@volcren/player")
local Toplevel = require("@volcren/toplevel")
local Widgets = require("@volcren/widgets")

local CargoHold = {}

CargoHold.GROUP = 943
CargoHold.USED = 4
CargoHold.CAPACITY = 5
CargoHold.ITEMS = 10
CargoHold.INVENTORY_GROUP = 944
CargoHold.INVENTORY_ITEMS = 1
CargoHold.NOTICE_DISMISS = 8
CargoHold.NAME = "cargo hold"
CargoHold.OPEN_OPTION = "Open"
CargoHold.DEPOSIT_HELD_OPTION = "Deposit-held"
CargoHold.WITHDRAW = "Withdraw"
CargoHold.DEPOSIT = "Deposit"
CargoHold.DISMISS_OPTION = "Dismiss"
CargoHold.STEPS = { 10, 5, 1 }
CargoHold.WAIT_MS = 4000
CargoHold.WALK_MS = 12000
CargoHold.POLL_MS = 120

local function wait(check: () -> boolean): boolean
	return Widgets.wait_for(check, CargoHold.WAIT_MS, CargoHold.POLL_MS)
end

local function number_in(child: number): number?
	local w = Host.widget(CargoHold.GROUP, child)
	return if w and not w.hidden and w.text then tonumber(w.text) else nil
end

local function slots(group: number, child: number, item: number): { Widget }
	local found: { Widget } = {}
	for _, w in ipairs(Host.widget_children(group, child) or {}) do
		if not w.hidden and w.item_id == item then
			table.insert(found, w)
		end
	end
	return found
end

local function option(prefix: string, slot: Widget, left: number, have: number): string
	if slot.action == prefix then
		return prefix
	end
	if left >= have then
		return `{prefix}-All`
	end
	for _, step in ipairs(CargoHold.STEPS) do
		if left >= step then
			return `{prefix}-{step}`
		end
	end
	return `{prefix}-1`
end

local function move(
	prefix: string,
	group: number,
	child: number,
	item: number,
	count: () -> number,
	amount: number?,
	into: (() -> number)?
): boolean
	local have = count()
	local goal = have - math.min(amount or have, have)
	while count() > goal do
		local slot = slots(group, child, item)[1]
		local before, received = count(), if into then into() else 0
		if
			slot == nil
			or not Interact.with(slot, option(prefix, slot, before - goal, before), nil, false)
			or not wait(function(): boolean
				return count() < before and (into == nil or into() >= received + before - count())
			end)
		then
			Log.log("CargoHold", `couldn't {string.lower(prefix)} item {item}`)
			return false
		end
	end
	return true
end

function CargoHold.find(): Loc?
	for _, loc in ipairs(Objects.find() or {}) do
		if loc.view == nil and loc.name and string.find(string.lower(loc.name), CargoHold.NAME, 1, true) then
			return loc
		end
	end
	return nil
end

function CargoHold.is_open(): boolean
	return number_in(CargoHold.CAPACITY) ~= nil
end

function CargoHold.open(): boolean
	if CargoHold.is_open() then
		return true
	end
	local hold = CargoHold.find()
	if hold == nil then
		Log.log("CargoHold", "the boat has no cargo hold")
		return false
	end
	if Objects.interact(hold, CargoHold.OPEN_OPTION, false, nil, nil, true) then
		local deadline = Host.time() + CargoHold.WALK_MS
		local still_since = Host.time()
		while Host.time() < deadline and Host.time() - still_since < CargoHold.WAIT_MS do
			if CargoHold.is_open() then
				return true
			end
			if Player.in_transit() or Player.is_moving() then
				still_since = Host.time()
			end
			Host.sleep(CargoHold.POLL_MS)
		end
		if CargoHold.is_open() then
			return true
		end
	end
	Log.log("CargoHold", "the cargo hold didn't open")
	return false
end

function CargoHold.close(): boolean
	if not CargoHold.is_open() then
		return true
	end
	return Toplevel.escape_clear() and wait(function(): boolean
		return not CargoHold.is_open()
	end)
end

function CargoHold.used(): number?
	return if CargoHold.is_open() then number_in(CargoHold.USED) else nil
end

function CargoHold.capacity(): number?
	return number_in(CargoHold.CAPACITY)
end

function CargoHold.space(): number?
	local used, capacity = CargoHold.used(), CargoHold.capacity()
	return if used and capacity then capacity - used else nil
end

function CargoHold.count(item: number): number?
	if not CargoHold.is_open() then
		return nil
	end
	local total = 0
	for _, w in ipairs(slots(CargoHold.GROUP, CargoHold.ITEMS, item)) do
		total += w.item_quantity
	end
	return total
end

function CargoHold.withdraw(item: number, amount: number?): boolean
	if not CargoHold.open() then
		return false
	end
	local in_hold, in_inventory = CargoHold.count(item) or 0, Inventory.count(item) or 0
	local function taken(): number
		return math.max(in_hold - (CargoHold.count(item) or 0), (Inventory.count(item) or 0) - in_inventory)
	end
	local want = amount or in_hold
	local stacks = (Host.item_stackable({ item }) or {})[1] == true
	while taken() < want do
		local slot = slots(CargoHold.GROUP, CargoHold.ITEMS, item)[1]
		local before = taken()
		if
			slot == nil
			or not Interact.with(
				slot,
				option(
					CargoHold.WITHDRAW,
					slot,
					want - before,
					if stacks
						then CargoHold.count(item) or 0
						else math.min(CargoHold.count(item) or 0, Inventory.free_slots() or 0)
				),
				nil,
				false
			)
			or not wait(function(): boolean
				return taken() > before
			end)
		then
			Log.log("CargoHold", `couldn't withdraw item {item}`)
			return false
		end
	end
	return true
end

function CargoHold.dismiss_notice(): boolean
	local button = Host.widget(CargoHold.INVENTORY_GROUP, CargoHold.NOTICE_DISMISS)
	if button == nil or button.hidden then
		return true
	end
	if
		Interact.with(button, CargoHold.DISMISS_OPTION, nil, false)
		and wait(function(): boolean
			local shown = Host.widget(CargoHold.INVENTORY_GROUP, CargoHold.NOTICE_DISMISS)
			return shown == nil or shown.hidden
		end)
	then
		return true
	end
	Log.log("CargoHold", "couldn't dismiss the notice over the inventory")
	return false
end

function CargoHold.deposit(item: number, amount: number?): boolean
	return CargoHold.open()
		and CargoHold.dismiss_notice()
		and move(
			CargoHold.DEPOSIT,
			CargoHold.INVENTORY_GROUP,
			CargoHold.INVENTORY_ITEMS,
			item,
			function(): number
				return Inventory.count(item) or 0
			end,
			amount,
			function(): number
				return CargoHold.count(item) or 0
			end
		)
end

function CargoHold.deposit_held(): boolean
	local hold = CargoHold.find()
	return hold ~= nil and Objects.interact(hold, CargoHold.DEPOSIT_HELD_OPTION, false, nil, nil, true)
end

return CargoHold
