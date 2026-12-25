--!strict
local Actions = require("./data/actions")
local Bonuses = require("./data/bonuses")
local Stats = require("@volcren/stats")
local Types = require("./types")

type Action = Types.Action
type Bonus = Types.Bonus
type Skill = Types.Skill

export type Chosen = { [string]: boolean }

local ROUNDING = 1e-6

local Calculator = {}

Calculator.MAX_XP = 200_000_000

local by_name: { [string]: Skill } = {}
local names: { string } = {}
for _, skill in Actions do
	by_name[skill.name] = skill
	table.insert(names, skill.name)
end
table.sort(names)

Calculator.skills = names

function Calculator.skill(name: string): Skill
	return by_name[name]
end

function Calculator.bonuses(skill: string): { Bonus }
	local found = {}
	for _, bonus in Bonuses do
		if bonus.skill == skill then
			table.insert(found, bonus)
		end
	end
	return found
end

function Calculator.toggle(chosen: Chosen, bonus: Bonus, on: boolean)
	if on then
		for _, other in bonus.conflicts or {} do
			chosen[other] = nil
		end
	end
	chosen[bonus.key] = if on then true else nil
end

local function applies(bonus: Bonus, action: Action): boolean
	if bonus.only and not table.find(bonus.only, action.key) then
		return false
	end
	if bonus.except and table.find(bonus.except, action.key) then
		return false
	end
	return bonus.methods == nil or (action.method ~= nil and table.find(bonus.methods, action.method) ~= nil)
end

function Calculator.xp_tenths(action: Action, bonuses: { Bonus }, chosen: Chosen, rate: number): number
	local xp = action.xp * 10 * rate
	for _, bonus in bonuses do
		if chosen[bonus.key] and applies(bonus, action) then
			xp *= bonus.value
		end
	end
	return math.floor(xp + ROUNDING)
end

function Calculator.actions(needed: number, tenths: number): number
	return if needed > 0 and tenths > 0 then math.ceil(needed * 10 / tenths) else 0
end

function Calculator.target(level: number, xp: number, wanted: number?, goal: number?): (number, number)
	for _, set in { wanted or 0, goal or 0 } do
		if set > xp then
			return Stats.level_for_xp(set), set
		end
	end
	local next_level = math.min(level + 1, Stats.MAX_VIRTUAL_LEVEL)
	return next_level, math.max(Stats.xp_for_level(next_level), xp)
end

return Calculator
