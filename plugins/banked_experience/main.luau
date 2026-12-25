--!strict
local Calculator = require("./calculator")
local Host = require("@volcren/host")
local Item = require("@volcren/item")
local Plugin = require("@volcren/plugin")
local Storage = require("./storage")

type Row = Calculator.Row
type Panel = Plugin.Panel

local SELECTED = 0x857860
local GREEN = 0x3fa34d
local RED = 0xc0392b
local ORANGE = 0xd08020
local LIGHT_RED = 0xff7060
local LIGHT_GREEN = 0x60e070

local function choices(): Calculator.Choices & { skill: string }
	local saved = Plugin.load("choices")
	local function part(key: string): any
		local value = if type(saved) == "table" then saved[key] else nil
		return if type(value) == "table" then value else {}
	end
	local skill = if type(saved) == "table" then saved.skill else nil
	return {
		skill = if table.find(Calculator.skills, skill) then skill else Calculator.skills[1],
		activities = part("activities"),
		ignored = part("ignored"),
		modifiers = part("modifiers"),
	}
end

local chosen = choices()
local selected: string? = nil
local selected_need: number? = nil
local modifiers_open = false

local function save()
	Plugin.save("choices", chosen)
end

local function number_text(value: number): string
	local whole = math.floor(math.abs(value) * 100 + 0.5)
	local digits = string.format("%d", whole // 100)
	local grouped = string.gsub(string.reverse(digits), "(%d%d%d)", "%1,")
	local text = string.gsub(string.reverse(grouped), "^,", "")
	local cents = whole % 100
	if cents > 0 then
		text ..= string.gsub(string.format(".%02d", cents), "0$", "")
	end
	return if value < 0 then `-{text}` else text
end

local function name_of(id: number): string
	return Item.name(id) or `Item {id}`
end

local function draw_modifiers(panel: Panel)
	local modifiers = Calculator.modifiers(chosen.skill)
	if #modifiers == 0 then
		return
	end
	panel:checkbox("Show bonuses", modifiers_open, function(on)
		modifiers_open = on
	end)
	panel:gap(4)
	if not modifiers_open then
		return
	end
	for _, modifier in modifiers do
		if modifier.pieces == nil then
			panel:checkbox(modifier.name, chosen.modifiers[modifier.key] == true, function(on)
				Calculator.toggle(chosen, modifier, on)
				save()
			end)
			panel:gap(2)
			continue
		end
		panel:label(`{modifier.name}:`)
		for _, piece in modifier.pieces do
			local key = Calculator.piece_key(modifier, piece)
			local effect = if modifier.save_each
				then `saves {modifier.save_each * 100}%`
				else `+{math.round(piece.bonus * 1000) / 10}%`
			panel:checkbox(`{piece.name} ({effect})`, chosen.modifiers[key] == true, function(on)
				chosen.modifiers[key] = if on then true else nil
				save()
			end)
			panel:gap(2)
		end
	end
	panel:gap(4)
end

local function draw_selected(panel: Panel, row: Row, input: Calculator.Input)
	panel:item({ id = row.id, count = row.count, name = name_of(row.id) }, `{number_text(row.xp)} xp`)
	local activity = row.activity
	if activity == nil then
		panel:label("Your level is too low to use it.", { color = LIGHT_RED })
	elseif #row.activities == 1 then
		panel:value(activity.name, `{number_text(row.xp_each)} xp each`)
	else
		local names, at = {}, 1
		for index, option in row.activities do
			local xp = Calculator.xp_each(option, input)
			names[index] = if xp > 0 then `{option.name} ({number_text(xp)} xp)` else option.name
			if option == activity then
				at = index
			end
		end
		panel:dropdown("Activity", names, at, function(index)
			chosen.activities[row.item.key] = row.activities[index].key
			save()
		end)
	end
	if activity and activity.random then
		panel:label("Partly luck, so this is an average.", { font = "small" })
	end
	local output = activity and activity.output
	if output and output.count ~= 1 then
		panel:value("Makes", `{number_text(math.floor(row.count * output.count))} x {name_of(output.id)}`)
	end
	panel:checkbox("Count in the total", not row.ignored, function(on)
		chosen.ignored[row.item.key] = if on then nil else true
		save()
	end)
	panel:gap(6)
end

local function draw_needs(panel: Panel, rows: { Row }, owned: { [number]: number })
	local needs = Calculator.needs(rows, owned)
	if #needs == 0 then
		return
	end
	panel:header("Secondaries")
	local cells: { Plugin.Item } = {}
	local shown = needs[1]
	for index, need in needs do
		if need.id == selected_need then
			shown = need
		end
		cells[index] = {
			id = need.id,
			count = need.needed,
			name = name_of(need.id),
			color = if need.owned >= need.needed then GREEN else RED,
		}
	end
	local left = shown.owned - shown.needed
	panel:item(
		{ id = shown.id, count = shown.needed, name = name_of(shown.id) },
		`Have {number_text(shown.owned)}, need {number_text(shown.needed)}`
	)
	panel:label(
		if left >= 0 then `{number_text(left)} left over` else `{number_text(-left)} short`,
		{ color = if left >= 0 then LIGHT_GREEN else LIGHT_RED }
	)
	panel:gap(4)
	panel:grid(cells, function(index)
		selected_need = needs[index].id
	end)
end

local function draw(panel: Panel)
	panel:dropdown("Skill", Calculator.skills, table.find(Calculator.skills, chosen.skill) or 1, function(index)
		chosen.skill = Calculator.skills[index]
		selected, selected_need = nil, nil
		save()
	end)
	if not Storage.bank_seen() then
		panel:gap(8)
		panel:label("Open your bank once to", { centered = true })
		panel:label("see your experience.", { centered = true })
		return
	end

	local level, xp = 1, 0
	for _, skill in Host.game_state().skills or {} do
		if skill.name == chosen.skill then
			level, xp = skill.real_level, skill.xp
		end
	end
	local owned = Storage.owned()
	local input: Calculator.Input = {
		skill = chosen.skill,
		level = if Plugin.setting("respect_level") then level + (Plugin.setting("boost") :: number) else nil,
		outputs = Plugin.setting("outputs") :: boolean,
		xp_rate = Plugin.setting("xp_rate") :: number,
		owned = owned,
		choices = chosen,
	}
	local rows = Calculator.rows(input)
	local total = Calculator.total(rows)
	local after, next_level, left = Calculator.after(xp, total)

	panel:value("Banked", `{number_text(total)} xp`)
	panel:value("Level", if after > level then `{level} to {after}` else tostring(level))
	if left > 0 then
		panel:value(`Level {next_level} needs`, `{number_text(left)} xp`)
	end
	panel:gap(4)
	draw_modifiers(panel)
	if #rows == 0 then
		panel:gap(8)
		panel:label("Nothing banked for this skill.", { centered = true })
		return
	end

	local cells: { Plugin.Item } = {}
	local current = rows[1]
	for _, row in rows do
		if row.item.key == selected then
			current = row
		end
	end
	for index, row in rows do
		local color: number? = nil
		if row == current then
			color = SELECTED
		elseif row.ignored then
			color = RED
		elseif row.activity and row.activity.random then
			color = ORANGE
		end
		cells[index] = { id = row.id, count = row.count, name = name_of(row.id), color = color }
	end
	draw_selected(panel, current, input)
	panel:grid(cells, function(index)
		selected = rows[index].item.key
	end)
	if Plugin.setting("secondaries") then
		draw_needs(panel, rows, owned)
	end
end

return Plugin.new({ title = "Calculator", draw = draw, update = Storage.update })
