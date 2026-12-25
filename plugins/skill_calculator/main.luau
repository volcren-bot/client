--!strict
local Calculator = require("./calculator")
local Host = require("@volcren/host")
local Item = require("@volcren/item")
local Plugin = require("@volcren/plugin")
local Stats = require("@volcren/stats")
local Types = require("./types")

type Action = Types.Action
type Panel = Plugin.Panel

type Choices = {
	skill: string,
	targets: { [string]: number },
	bonuses: Calculator.Chosen,
}

local SELECTED = 0x857860
local GREEN = 0x3fa34d
local RED = 0xc0392b
local ORANGE = 0xd08020

local function choices(): Choices
	local saved = Plugin.load("choices")
	local function part(key: string): any
		local value = if type(saved) == "table" then saved[key] else nil
		return if type(value) == "table" then value else {}
	end
	local skill = if type(saved) == "table" then saved.skill else nil
	return {
		skill = if table.find(Calculator.skills, skill) then skill else Calculator.skills[1],
		targets = part("targets"),
		bonuses = part("bonuses"),
	}
end

local chosen = choices()
local selected: { [string]: boolean } = {}
local several = false
local bonuses_open = false
local search = ""

local function save()
	Plugin.save("choices", chosen)
end

local function number_text(value: number): string
	local tenths = math.round(value * 10)
	local grouped = string.gsub(string.reverse(string.format("%d", tenths // 10)), "(%d%d%d)", "%1,")
	local text = string.gsub(string.reverse(grouped), "^,", "")
	return if tenths % 10 > 0 then `{text}.{tenths % 10}` else text
end

local function plural(count: number): string
	return if count == 1 then "1 action" else `{number_text(count)} actions`
end

local function name_of(action: Action): string
	return action.name or (action.item and Item.name(action.item)) or `Item {action.item}`
end

local function load_names(actions: { Action })
	local ids = {}
	for _, action in actions do
		if action.name == nil and action.item then
			table.insert(ids, action.item)
		end
	end
	Item.names(ids)
end

local function draw_target(panel: Panel, level: number, xp: number, goal: number?): number
	local wanted = chosen.targets[chosen.skill]
	local target, target_xp = Calculator.target(level, xp, wanted, goal)
	panel:value("Level", `{level} ({number_text(xp)} xp)`)
	local function set(wanted_xp: number?)
		chosen.targets[chosen.skill] = wanted_xp
		save()
	end
	if xp < Calculator.MAX_XP then
		panel:gap(4)
		if level < Stats.MAX_VIRTUAL_LEVEL then
			panel:spinner("Target level", level, Stats.MAX_VIRTUAL_LEVEL, target, function(value)
				set(Stats.xp_for_level(value))
			end)
		end
		panel:number("Target XP", xp + 1, Calculator.MAX_XP, target_xp, set)
	end
	if goal and goal > xp then
		panel:checkbox("Use the goal set in the game", wanted == nil or wanted <= xp, function(on)
			set(if on then nil else target_xp)
		end)
		panel:gap(4)
	end
	panel:value("Needed", `{number_text(target_xp - xp)} xp`)
	panel:gap(4)
	return target_xp - xp
end

local function draw_bonuses(panel: Panel, bonuses: { Types.Bonus })
	if #bonuses == 0 then
		return
	end
	panel:checkbox("Show bonuses", bonuses_open, function(on)
		bonuses_open = on
	end)
	panel:gap(4)
	if not bonuses_open then
		return
	end
	for _, bonus in bonuses do
		local effect = `x{math.round(bonus.value * 1000) / 1000}`
		panel:checkbox(`{bonus.name} ({effect})`, chosen.bonuses[bonus.key] == true, function(on)
			Calculator.toggle(chosen.bonuses, bonus, on)
			save()
		end)
		panel:gap(2)
	end
	panel:gap(4)
end

local function draw(panel: Panel)
	panel:dropdown("Skill", Calculator.skills, table.find(Calculator.skills, chosen.skill) or 1, function(index)
		chosen.skill = Calculator.skills[index]
		selected = {}
		search = ""
		save()
	end)

	local stat = Stats.get(chosen.skill)
	if stat == nil then
		panel:gap(8)
		panel:label("Log in to see your level.", { centered = true })
		return
	end
	local skill = Calculator.skill(chosen.skill)
	local level = Stats.level_for_xp(stat.xp)
	local needed = draw_target(panel, level, stat.xp, Host.varp(skill.goal))
	local target = Stats.level_for_xp(stat.xp + needed)
	local bonuses = Calculator.bonuses(chosen.skill)
	draw_bonuses(panel, bonuses)

	load_names(skill.actions)
	if not several and next(selected) == nil then
		selected = { [skill.actions[1].key] = true }
	end
	local rate = Plugin.setting("xp_rate") :: number
	local wanted = string.lower(search)
	local cells: { Plugin.Item } = {}
	local shown: { Plugin.Item } = {}
	local shown_keys: { string } = {}
	local picked: { number } = {}
	local tenths: { number } = {}
	for index, action in skill.actions do
		tenths[index] = Calculator.xp_tenths(action, bonuses, chosen.bonuses, rate)
		local color = if level >= action.level then GREEN elseif target > action.level then ORANGE else RED
		if selected[action.key] then
			color = SELECTED
			table.insert(picked, index)
		end
		cells[index] = {
			id = action.item,
			sprite = action.sprite,
			count = Calculator.actions(needed, tenths[index]),
			name = name_of(action),
			color = color,
		}
		if string.find(string.lower(cells[index].name), wanted, 1, true) then
			table.insert(shown, cells[index])
			table.insert(shown_keys, action.key)
		end
	end

	panel:checkbox("Select several", several, function(on)
		several = on
		if not on then
			selected = {}
		end
	end)
	panel:gap(4)
	if #picked == 0 then
		panel:label("Pick an action below.")
	elseif #picked == 1 then
		local index = picked[1]
		local cell = cells[index]
		panel:item(
			{ id = cell.id, sprite = cell.sprite, count = 1, name = cell.name },
			`Level {skill.actions[index].level}, {number_text(tenths[index] / 10)} xp each`
		)
		panel:value("Needed", plural(cell.count))
	else
		local sum = 0
		for _, index in picked do
			sum += tenths[index]
		end
		panel:value(`{#picked} actions together`, `{number_text(sum / 10)} xp`)
		panel:value("Needed of each", number_text(Calculator.actions(needed, sum)))
	end
	panel:gap(6)
	panel:edit("Search", search, function(text)
		search = text
	end)
	if #shown == 0 then
		panel:label("Nothing matches.", { centered = true })
		return
	end
	panel:grid(shown, function(index)
		local key = shown_keys[index]
		if not several then
			selected = { [key] = true }
		else
			selected[key] = if selected[key] then nil else true
		end
	end)
end

return Plugin.new({ title = "Calculator", draw = draw })
