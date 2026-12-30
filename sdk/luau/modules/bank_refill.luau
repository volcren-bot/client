--!strict
local Bankmain = require("@volcren/bankmain")
local Consumables = require("@volcren/consumables")
local Host = require("@volcren/host")
local Inventory = require("@volcren/inventory")
local Item = require("@volcren/item")
local ItemData = require("@volcren/item_data")
local Log = require("@volcren/log")
local Random = require("@volcren/random")
local Widgets = require("@volcren/widgets")

export type Stat = "Hitpoints" | "Prayer"
type Families = { [Consumables.Consumable]: boolean }
type Choice = { family: Consumables.Consumable, id: number, gain: number, score: number }

local BankRefill = {
	STATS = table.freeze({ "Hitpoints", "Prayer" }) :: { Stat },
	OPTIONS = table.freeze({ Hitpoints = "Eat", Prayer = "Drink" }) :: { [Stat]: string },
	MISSING_SHARE = 0.1,
	BITE_COST = 150,
	UNPRICED_PER_POINT = 50,
	CONSUME_MS = 1800,
	RISE_TIMEOUT_MS = 1800,
	MAX_TRIES = 3,
	POLL_MS = 50,
}

local function missing(stat: Stat): number
	local levels = Consumables.levels()
	local level = levels and levels[stat]
	return if level then math.max(0, level.real - level.level) else 0
end

local function is_needed(stat: Stat): boolean
	local levels = Consumables.levels()
	local level = levels and levels[stat]
	return level ~= nil and level.real - level.level >= math.max(1, level.real * BankRefill.MISSING_SHARE)
end

function BankRefill.needed(): { Stat }
	local needed: { Stat } = {}
	for _, stat in ipairs(BankRefill.STATS) do
		if is_needed(stat) then
			table.insert(needed, stat)
		end
	end
	return needed
end

local function gain_from(c: Consumables.Consumable, stat: Stat): number
	local levels = Consumables.levels()
	local level = levels and levels[stat]
	if levels == nil or level == nil then
		return 0
	end
	level.level = 1
	local gain = 0
	for changed, outcome in pairs(Consumables.result(c.ids[1], levels) or {}) do
		if outcome.low < outcome.from then
			return 0
		end
		if changed == stat then
			gain = outcome.low - outcome.from
		end
	end
	return gain
end

local function doses_of(name: string?): number
	return tonumber(string.match(name or "", "%((%d)%)$")) or 1
end

local function choose(stat: Stat, only: Families?): Choice?
	local short = missing(stat)
	local found: { Choice } = {}
	local ids: { Item.Item } = {}
	local doses: { number } = {}
	for _, item in ipairs(Bankmain.items() or {}) do
		local c = if item.id > 0 and item.quantity > 0 then Consumables.get(item.id) else nil
		local allowed = c ~= nil and c.option == BankRefill.OPTIONS[stat] and (only == nil or only[c] == true)
		local gain = if c and allowed then gain_from(c, stat) else 0
		if c and gain > 0 then
			table.insert(found, { family = c, id = item.id, gain = gain, score = 0 })
			table.insert(ids, item.id)
			table.insert(doses, doses_of(item.name))
		end
	end
	local prices: { number? } = (if #ids > 0 then ItemData.prices(ids) else nil) or {}
	local best: Choice?, best_doses = nil, 0
	for i, choice in ipairs(found) do
		local price = prices[i]
		local each = if price then price / doses[i] else choice.gain * BankRefill.UNPRICED_PER_POINT
		choice.score = math.ceil(short / choice.gain) * (each + BankRefill.BITE_COST)
		if best == nil or choice.score < best.score then
			best, best_doses = choice, doses[i]
		end
	end
	for i, choice in ipairs(found) do
		if best and choice.family == best.family and doses[i] < best_doses then
			best, best_doses = choice, doses[i]
		end
	end
	return best
end

local function held_slot(family: Consumables.Consumable): number?
	local best: number?, fewest = nil, math.huge
	for _, item in ipairs(Inventory.items() or {}) do
		local doses = doses_of(item.name)
		if item.id > 0 and Consumables.get(item.id) == family and doses < fewest then
			best, fewest = item.slot, doses
		end
	end
	return best
end

local function take(stat: Stat, only: Families?): (Choice?, string?)
	local choice = choose(stat, only)
	if choice == nil then
		return nil, `the bank has nothing to restore {stat}`
	end
	if held_slot(choice.family) then
		return choice, nil
	end
	local wanted = if stat == "Hitpoints" then math.ceil(missing(stat) / choice.gain) else 1
	if Inventory.is_full() and not Bankmain.deposit_inventory() then
		return nil, "couldn't make room in the inventory"
	end
	Widgets.wait_within(function(): boolean
		return not Inventory.is_full()
	end, BankRefill.RISE_TIMEOUT_MS, BankRefill.POLL_MS)
	local amount = math.min(wanted, Inventory.free_slots() or 1)
	if not Bankmain.withdraw(choice.id, amount, false) then
		return nil, `couldn't withdraw {choice.family.name}`
	end
	Widgets.wait_within(function(): boolean
		return held_slot(choice.family) ~= nil
	end, BankRefill.RISE_TIMEOUT_MS, BankRefill.POLL_MS)
	Log.log("BankRefill", `{stat} is {missing(stat)} short: using {choice.family.name}`)
	return choice, nil
end

function BankRefill.refill(items: { number }?): (boolean, string?)
	if not Bankmain.is_open() then
		return false, "the bank isn't open"
	end
	local only: Families? = nil
	if items then
		local families: Families = {}
		for _, id in ipairs(items) do
			local c = Consumables.get(id)
			if c then
				families[c] = true
			end
		end
		only = families
	end
	local choices: { [Stat]: Choice } = {}
	local tries = 0
	while #BankRefill.needed() > 0 do
		local before: { [Stat]: number } = {}
		for _, stat in ipairs(BankRefill.needed()) do
			local choice = choices[stat]
			if choice == nil or held_slot(choice.family) == nil then
				local taken, why = take(stat, only)
				if taken == nil then
					return false, why
				end
				choice, choices[stat] = taken, taken
			end
			before[stat] = missing(stat)
		end
		local used_at = Host.time()
		for _, stat in ipairs(BankRefill.STATS) do
			local slot = if before[stat] then held_slot(choices[stat].family) else nil
			if slot then
				Bankmain.inventory.interact_slot(slot, BankRefill.OPTIONS[stat])
			end
		end
		local rose = Widgets.wait_within(function(): boolean
			for stat, short in pairs(before) do
				if missing(stat) >= short then
					return false
				end
			end
			return true
		end, BankRefill.RISE_TIMEOUT_MS, BankRefill.POLL_MS)
		tries = if rose then 0 else tries + 1
		if tries >= BankRefill.MAX_TRIES then
			return false, "eating or drinking at the bank didn't restore anything"
		end
		local rest = BankRefill.CONSUME_MS - (Host.time() - used_at)
		if rest > 0 and #BankRefill.needed() > 0 then
			Host.sleep(rest + Random.int(20, 250))
		end
	end
	return true, nil
end

return BankRefill
