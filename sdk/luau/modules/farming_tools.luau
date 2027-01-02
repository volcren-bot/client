--!strict
local Host = require("@volcren/host")
type Npc = Host.Npc
type Widget = Host.Widget
local Chat = require("@volcren/chat")
local Interact = require("@volcren/interact")
local Inventory = require("@volcren/inventory")
local Log = require("@volcren/log")
local Npcs = require("@volcren/npcs")
local Toplevel = require("@volcren/toplevel")
local Varbits = require("@volcren/varbits")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local FarmingTools = {}

export type Tool =
	"rake"
	| "dibber"
	| "spade"
	| "secateurs"
	| "watering can"
	| "trowel"
	| "plant cure"
	| "bottomless bucket"
	| "bucket"
	| "compost"
	| "supercompost"
	| "ultracompost"
export type Amount = number | "All"
export type Stored = { tool: Tool, id: number, quantity: number, capacity: number }

type Slot = { stored: number, carried: number, single: boolean }

FarmingTools.GROUP = 125
FarmingTools.SIDE_GROUP = 126
FarmingTools.FRAME = 1
FarmingTools.DEPOSIT_INVENTORY = 20
FarmingTools.NPC = "Tool Leprechaun"
FarmingTools.OPTION = "Exchange"
FarmingTools.CLOSE_OPTION = "Close"
FarmingTools.DEPOSIT_OPTION = "Deposit inventory"
FarmingTools.NOTE_OPTION = "Banknotes"
FarmingTools.QUERY = "Enter amount"
FarmingTools.OPEN_TIMEOUT_MS = 6000
FarmingTools.TIMEOUT_MS = 2500
FarmingTools.POLL_MS = 50
FarmingTools.BARBARIAN_PLANTING_VARBIT = 9609
FarmingTools.BARBARIAN_PLANTING_DONE = 3

FarmingTools.TOOLS = table.freeze({
	"rake",
	"dibber",
	"spade",
	"secateurs",
	"watering can",
	"trowel",
	"plant cure",
	"bottomless bucket",
	"bucket",
	"compost",
	"supercompost",
	"ultracompost",
} :: { Tool })

FarmingTools.SLOTS = table.freeze({
	rake = { stored = 8, carried = 1, single = false },
	dibber = { stored = 9, carried = 2, single = false },
	spade = { stored = 10, carried = 3, single = false },
	secateurs = { stored = 11, carried = 4, single = false },
	["watering can"] = { stored = 12, carried = 5, single = true },
	trowel = { stored = 13, carried = 6, single = false },
	["plant cure"] = { stored = 14, carried = 7, single = false },
	["bottomless bucket"] = { stored = 15, carried = 8, single = true },
	bucket = { stored = 16, carried = 9, single = false },
	compost = { stored = 17, carried = 10, single = false },
	supercompost = { stored = 18, carried = 11, single = false },
	ultracompost = { stored = 19, carried = 12, single = false },
} :: { [Tool]: Slot })

function FarmingTools.can_plant_by_hand(): boolean
	return Varbits.get(FarmingTools.BARBARIAN_PLANTING_VARBIT) == FarmingTools.BARBARIAN_PLANTING_DONE
end

function FarmingTools.is_open(): boolean
	return Toplevel.is_open(FarmingTools.GROUP)
end

local function icon(group: number, child: number): Widget?
	for _, part in ipairs(Host.widget_children(group, child) or {}) do
		if part.item_id > 0 then
			return part
		end
	end
	return nil
end

local function capacity_of(child: number): number?
	for _, part in ipairs(Host.widget_children(FarmingTools.GROUP, child) or {}) do
		local most = string.match(part.text or "", "^%d+/(%d+)$")
		if most then
			return tonumber(most)
		end
	end
	return nil
end

function FarmingTools.stored(tool: Tool): Stored?
	if not FarmingTools.is_open() then
		return nil
	end
	local child = FarmingTools.SLOTS[tool].stored
	local item = icon(FarmingTools.GROUP, child)
	local capacity = capacity_of(child)
	if item == nil or capacity == nil then
		return nil
	end
	return { tool = tool, id = item.item_id, quantity = item.item_quantity, capacity = capacity }
end

function FarmingTools.items(): { Stored }?
	local all: { Stored } = {}
	for _, tool in ipairs(FarmingTools.TOOLS) do
		local stored = FarmingTools.stored(tool)
		if stored == nil then
			return nil
		end
		table.insert(all, stored)
	end
	return all
end

function FarmingTools.quantity(tool: Tool): number?
	local stored = FarmingTools.stored(tool)
	return if stored then stored.quantity else nil
end

function FarmingTools.carried(tool: Tool): number?
	if not FarmingTools.is_open() then
		return nil
	end
	local item = icon(FarmingTools.SIDE_GROUP, FarmingTools.SLOTS[tool].carried)
	return if item then item.item_quantity else nil
end

function FarmingTools.open(npc: Npc?): boolean
	if not FarmingTools.is_open() then
		local here = Walker.position()
		local leprechaun = npc or (if here then Npcs.nearest(FarmingTools.NPC, here) else nil)
		if leprechaun == nil then
			Log.log("FarmingTools", "no tool leprechaun nearby")
			return false
		end
		Toplevel.wait_reopen()
		if not Npcs.approach(leprechaun, FarmingTools.OPTION) then
			return false
		end
	end
	return Widgets.wait_within(function(): boolean
		return FarmingTools.items() ~= nil
	end, FarmingTools.OPEN_TIMEOUT_MS, FarmingTools.POLL_MS)
end

local function close_button(): Widget?
	for _, part in ipairs(Host.widget_children(FarmingTools.GROUP, FarmingTools.FRAME) or {}) do
		if part.action == FarmingTools.CLOSE_OPTION then
			return part
		end
	end
	return nil
end

function FarmingTools.close(): boolean
	return Toplevel.close(FarmingTools.GROUP, close_button)
end

local function choose(group: number, child: number, option: string): boolean
	local cell = Widgets.get(group, child)
	return cell ~= nil and Interact.with(cell, option, nil, false) == true
end

local function pick(group: number, child: number, verb: string, single: boolean, amount: Amount): boolean
	if single then
		return choose(group, child, verb)
	end
	if amount == 1 or amount == 5 or amount == "All" then
		return choose(group, child, `{verb}-{amount}`)
	end
	return choose(group, child, `{verb}-X`)
		and Chat.answer_query(FarmingTools.QUERY, tostring(amount), FarmingTools.TIMEOUT_MS)
end

local function changes(tool: Tool, before: number, step: number): boolean
	return Widgets.wait_within(function(): boolean
		local now = FarmingTools.quantity(tool)
		return now ~= nil and (now - before) * step > 0
	end, FarmingTools.TIMEOUT_MS, FarmingTools.POLL_MS)
end

function FarmingTools.withdraw(tool: Tool, amount: Amount): boolean
	local before = FarmingTools.quantity(tool)
	if before == nil or before == 0 or (Inventory.free_slots() or 0) == 0 then
		return false
	end
	local slot = FarmingTools.SLOTS[tool]
	return pick(FarmingTools.GROUP, slot.stored, "Remove", slot.single, amount) and changes(tool, before, -1)
end

function FarmingTools.withdraw_noted(tool: Tool): boolean
	local before = FarmingTools.quantity(tool)
	local slot = FarmingTools.SLOTS[tool]
	if before == nil or before == 0 or slot.single or (Inventory.free_slots() or 0) == 0 then
		return false
	end
	return choose(FarmingTools.GROUP, slot.stored, FarmingTools.NOTE_OPTION) and changes(tool, before, -1)
end

function FarmingTools.store(tool: Tool, amount: Amount): boolean
	local before = FarmingTools.quantity(tool)
	if before == nil or (FarmingTools.carried(tool) or 0) == 0 then
		return false
	end
	local slot = FarmingTools.SLOTS[tool]
	return pick(FarmingTools.SIDE_GROUP, slot.carried, "Store", slot.single, amount) and changes(tool, before, 1)
end

local function carries_any(): boolean
	for _, tool in ipairs(FarmingTools.TOOLS) do
		if (FarmingTools.carried(tool) or 0) > 0 then
			return true
		end
	end
	return false
end

local function total(): number?
	local sum = 0
	for _, stored in ipairs(FarmingTools.items() or {}) do
		sum += stored.quantity
	end
	return if sum > 0 or FarmingTools.is_open() then sum else nil
end

function FarmingTools.deposit_inventory(): boolean
	local before = total()
	if before == nil or not carries_any() then
		return false
	end
	return choose(FarmingTools.GROUP, FarmingTools.DEPOSIT_INVENTORY, FarmingTools.DEPOSIT_OPTION)
		and Widgets.wait_within(function(): boolean
			local now = total()
			return now ~= nil and now > before
		end, FarmingTools.TIMEOUT_MS, FarmingTools.POLL_MS)
end

return FarmingTools
