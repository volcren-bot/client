--!strict
local Host = require("@volcren/host")
local Modifiers = require("./data/modifiers")
local Training = require("./data/training")
local Types = require("./types")

type Item = Types.Item
type Activity = Types.Activity

export type Choices = {
	activities: { [string]: string },
	ignored: { [string]: boolean },
	modifiers: { [string]: boolean },
}

export type Input = {
	skill: string,
	level: number?,
	outputs: boolean,
	xp_rate: number,
	owned: { [number]: number },
	choices: Choices,
}

export type Row = {
	item: Item,
	id: number,
	count: number,
	activity: Activity?,
	activities: { Activity },
	xp_each: number,
	xp: number,
	ignored: boolean,
}

export type Need = {
	id: number,
	needed: number,
	owned: number,
}

local MAX_XP = 200_000_000
local MAX_LEVEL = 126
local HERBS_PER_CAST = 27
local RUNES_PER_CAST = 2

local Calculator = {}

local by_skill: { [string]: { Item } } = {}
local item_of: { [string]: { [number]: Item } } = {}
local skills: { string } = {}

for _, item in Training.items do
	local list = by_skill[item.skill]
	if list == nil then
		list = {}
		by_skill[item.skill] = list
		item_of[item.skill] = {}
		table.insert(skills, item.skill)
	end
	table.insert(list, item)
	for _, id in item.ids do
		item_of[item.skill][id] = item
	end
end
table.sort(skills)

Calculator.skills = skills

local xp_at = { 0 }
do
	local points = 0
	for level = 1, MAX_LEVEL - 1 do
		points += math.floor(level + 300 * 2 ^ (level / 7))
		xp_at[level + 1] = math.floor(points / 4)
	end
end

function Calculator.level_at(xp: number): number
	local level = 1
	while level < MAX_LEVEL and xp >= xp_at[level + 1] do
		level += 1
	end
	return level
end

function Calculator.after(xp: number, gained: number): (number, number, number)
	local total = math.min(MAX_XP, math.floor(xp + gained))
	local level = Calculator.level_at(total)
	local next_level = math.min(level + 1, MAX_LEVEL)
	return level, next_level, math.max(xp_at[next_level] - total, 0)
end

function Calculator.modifiers(skill: string): { Types.Modifier }
	local found = {}
	for _, modifier in Modifiers do
		if modifier.skill == skill then
			table.insert(found, modifier)
		end
	end
	return found
end

function Calculator.piece_key(modifier: Types.Modifier, piece: Types.Piece): string
	return `{modifier.key}_{piece.key}`
end

function Calculator.toggle(choices: Choices, modifier: Types.Modifier, on: boolean)
	if on and modifier.group then
		for _, other in Modifiers do
			if other.group == modifier.group then
				choices.modifiers[other.key] = nil
			end
		end
	end
	choices.modifiers[modifier.key] = if on then true else nil
end

local function applies(modifier: Types.Modifier, activity: Activity): boolean
	if modifier.except and modifier.except[activity.key] then
		return false
	end
	return modifier.only == nil or modifier.only[activity.key] == true
end

local function worn(modifier: Types.Modifier, choices: Choices): (number, number)
	local pieces = modifier.pieces or {}
	local count, bonus = 0, 0
	for _, piece in pieces do
		if choices.modifiers[Calculator.piece_key(modifier, piece)] then
			count += 1
			bonus += piece.bonus
		end
	end
	if count == #pieces and modifier.set_bonus then
		bonus = modifier.set_bonus
	end
	return count, bonus
end

function Calculator.xp_each(activity: Activity, input: Input): number
	local xp, saved, used = activity.xp, 0, 1
	for _, modifier in Calculator.modifiers(input.skill) do
		if not applies(modifier, activity) then
			continue
		end
		if modifier.pieces then
			local count, bonus = worn(modifier, input.choices)
			xp += activity.xp * bonus
			used *= 1 - (modifier.save_each or 0) * count
		elseif input.choices.modifiers[modifier.key] then
			xp += activity.xp * ((modifier.xp or 1) - 1)
			saved += modifier.save or 0
		end
	end
	return math.round(xp / ((1 - saved) * used) * 100) / 100 * input.xp_rate
end

local function doable(item: Item, level: number?): { Activity }
	local found = {}
	for _, activity in item.activities do
		if level == nil or activity.level <= level then
			table.insert(found, activity)
		end
	end
	return found
end

local function chosen(activities: { Activity }, key: string?): Activity?
	for _, activity in activities do
		if activity.key == key then
			return activity
		end
	end
	return activities[1]
end

local function banked(item: Item, owned: { [number]: number }): number
	local count = 0
	for index, id in item.ids do
		count += (owned[id] or 0) * (if item.by_dose then index else 1)
	end
	return count
end

function Calculator.rows(input: Input): { Row }
	local rows: { Row } = {}
	local makers: { [Item]: { Row } } = {}
	local own: { [Row]: number } = {}
	for _, item in by_skill[input.skill] or {} do
		local activities = doable(item, input.level)
		local activity = chosen(activities, input.choices.activities[item.key])
		local row: Row = {
			item = item,
			id = item.ids[1],
			count = 0,
			activity = activity,
			activities = activities,
			xp_each = if activity then Calculator.xp_each(activity, input) else 0,
			xp = 0,
			ignored = input.choices.ignored[item.key] == true,
		}
		own[row] = banked(item, input.owned)
		table.insert(rows, row)
		local made = activity and activity.output and item_of[input.skill][activity.output.id]
		if made and input.outputs then
			local list = makers[made] or {}
			makers[made] = list
			table.insert(list, row)
		end
	end

	local function total(row: Row, seen: { [Row]: boolean }): number
		if seen[row] then
			return 0
		end
		seen[row] = true
		local count = own[row]
		for _, maker in makers[row.item] or {} do
			local output = maker.activity and maker.activity.output
			if output and not maker.ignored then
				count += total(maker, seen) * output.count
			end
		end
		seen[row] = nil
		return count
	end

	local shown = {}
	for _, row in rows do
		row.count = math.floor(total(row, {}))
		row.xp = row.count * row.xp_each
		if row.count > 0 then
			table.insert(shown, row)
		end
	end
	return shown
end

function Calculator.total(rows: { Row }): number
	local xp = 0
	for _, row in rows do
		if not row.ignored then
			xp += row.xp
		end
	end
	return xp
end

function Calculator.needs(rows: { Row }, owned: { [number]: number }): { Need }
	local needs: { Need } = {}
	local at: { [number]: Need } = {}

	local function add(id: number, needed: number, have: number)
		local need = at[id]
		if need == nil then
			need = { id = id, needed = 0, owned = have }
			at[id] = need
			table.insert(needs, need)
		end
		need.needed += needed
	end

	for _, row in rows do
		local key = row.activity and row.activity.needs
		local wanted = key and Training.needs[key]
		if wanted == nil or row.ignored then
			continue
		end
		for _, stack in wanted.stacks or {} do
			add(stack.id, stack.count * row.count, owned[stack.id] or 0)
		end
		if wanted.degrime then
			local casts = math.ceil(row.count / HERBS_PER_CAST)
			add(wanted.degrime, casts * RUNES_PER_CAST, owned[wanted.degrime] or 0)
		end
		if wanted.crushed then
			local have = 0
			for _, id in wanted.crushed do
				have += owned[id] or 0
			end
			add(wanted.crushed[#wanted.crushed], row.count, have)
		end
		if wanted.doses then
			local have = 0
			for doses, id in wanted.doses do
				have += (owned[id] or 0) * doses
			end
			add(wanted.doses[1], row.count, have)
		end
	end
	for _, need in needs do
		need.needed = math.ceil(need.needed - 1e-6)
	end
	return needs
end

local relevant: { [number]: boolean } = {}
for _, item in Training.items do
	for _, id in item.ids do
		relevant[id] = true
	end
end
for _, needs in Training.needs do
	for _, stack in needs.stacks or {} do
		relevant[stack.id] = true
	end
	for _, list in { needs.crushed or {}, needs.doses or {}, { needs.degrime } } do
		for _, id in list do
			relevant[id] = true
		end
	end
end

function Calculator.counted(slots: { Host.ItemSlot }): { [number]: number }
	local counts: { [number]: number } = {}
	for _, slot in slots do
		local id = Training.notes[slot.id] or slot.id
		if relevant[id] and slot.quantity > 0 then
			counts[id] = (counts[id] or 0) + slot.quantity
		end
	end
	return counts
end

return Calculator
