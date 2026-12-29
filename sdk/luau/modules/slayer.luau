--!strict
local AstralContact = require("@volcren/astral_contact")
local ChatOptions = require("@volcren/chat_options")
local Cs2 = require("@volcren/cs2")
local Host = require("@volcren/host")
local Log = require("@volcren/log")
local Npcs = require("@volcren/npcs")
local Players = require("@volcren/players")
local Quests = require("@volcren/quests")
local Random = require("@volcren/random")
local Stats = require("@volcren/stats")
local Toplevel = require("@volcren/toplevel")
local Varbits = require("@volcren/varbits")
local Varps = require("@volcren/varps")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Slayer = {}

export type MasterName =
	"Turael"
	| "Spria"
	| "Mazchna"
	| "Vannaka"
	| "Chaeldar"
	| "Konar"
	| "Nieve"
	| "Duradel"
	| "Krystilia"
	| "Mortimer"

export type Master = {
	id: number,
	name: MasterName,
	names: { string },
	npcs: { number },
	tile: Host.NavTile,
	combat: number,
	slayer: number,
	quest: string?,
}

export type Task = {
	creature: number,
	name: string,
	left: number,
	assigned: number,
	boss: boolean,
	area: string?,
	master: Master?,
}

Slayer.MASTER_VARBIT = 4067
Slayer.POINTS_VARBIT = 4068
Slayer.STREAK_VARBIT = 4069
Slayer.WILDERNESS_STREAK_VARBIT = 5617
Slayer.BOSS_VARBIT = 4723

Slayer.BOSS_CREATURE = 98
Slayer.CHOICE_GROUP = 236
Slayer.ASSIGNMENT = "Assignment"
Slayer.ASK = "I need another assignment"

Slayer.NEAR = 4
Slayer.ANSWER_MS = 10000
Slayer.ASSIGN_MS = 20000
Slayer.POLL_MS = 100

Slayer.MASTERS = {
	{
		id = 1,
		name = "Turael",
		names = { "Turael", "Aya" },
		npcs = { 13651, 13618, 13619 },
		tile = { x = 2931, y = 3536, plane = 0 },
		combat = 0,
		slayer = 1,
	},
	{
		id = 9,
		name = "Spria",
		names = { "Spria" },
		npcs = { 10440, 10432, 10433, 10434 },
		tile = { x = 3091, y = 3267, plane = 0 },
		combat = 0,
		slayer = 1,
		quest = "A Porcine of Interest",
	},
	{
		id = 2,
		name = "Mazchna",
		names = { "Mazchna", "Achtryn" },
		npcs = { 13652, 13620, 13621, 13653 },
		tile = { x = 3511, y = 3509, plane = 0 },
		combat = 20,
		slayer = 1,
		quest = "Priest in Peril",
	},
	{
		id = 3,
		name = "Vannaka",
		names = { "Vannaka" },
		npcs = { 403 },
		tile = { x = 3147, y = 9914, plane = 0 },
		combat = 40,
		slayer = 1,
	},
	{
		id = 4,
		name = "Chaeldar",
		names = { "Chaeldar" },
		npcs = { 404 },
		tile = { x = 2444, y = 4431, plane = 0 },
		combat = 70,
		slayer = 1,
		quest = "Lost City",
	},
	{
		id = 8,
		name = "Konar",
		names = { "Konar" },
		npcs = { 8623 },
		tile = { x = 1309, y = 3785, plane = 0 },
		combat = 75,
		slayer = 1,
	},
	{
		id = 6,
		name = "Nieve",
		names = { "Nieve", "Steve" },
		npcs = { 490, 6797, 6798, 7108, 7109, 7110 },
		tile = { x = 2432, y = 3423, plane = 0 },
		combat = 85,
		slayer = 1,
	},
	{
		id = 5,
		name = "Duradel",
		names = { "Duradel", "Kuradal" },
		npcs = { 13654, 13622, 13623 },
		tile = { x = 2869, y = 2982, plane = 1 },
		combat = 100,
		slayer = 50,
		quest = "Shilo Village",
	},
	{
		id = 7,
		name = "Krystilia",
		names = { "Krystilia" },
		npcs = { 7663 },
		tile = { x = 3109, y = 3516, plane = 0 },
		combat = 0,
		slayer = 1,
	},
	{
		id = 10,
		name = "Mortimer",
		names = { "Mortimer" },
		npcs = { 4462, 16175, 16294 },
		tile = { x = 2589, y = 8614, plane = 0 },
		combat = 100,
		slayer = 70,
	},
} :: { Master }

local CONFIG_INDEX = 2
local DBROW_ARCHIVE = 38
local DBTABLE_INDEX = 21

local TASKS = { table = 113, id = 0, name = 10 }
local AREAS = { table = 115, id = 0, name = 3 }
local BOSSES = { table = 116, id = 1, task = 4 }

local names: { [string]: string } = {}

local function dbrow(table_id: number, column: number, value: number): { [number]: Cs2.Column }?
	local index = Host.cache_file(DBTABLE_INDEX, table_id, column + 1)
	local rows = if index then Cs2.dbindex(index) else nil
	local found = if rows then rows[value] else nil
	local bytes = if found and found[1] then Host.cache_file(CONFIG_INDEX, DBROW_ARCHIVE, found[1]) else nil
	return if bytes then Cs2.dbrow(bytes) else nil
end

local function first(columns: { [number]: Cs2.Column }?, column: number): (number | string)?
	local c = if columns then columns[column] else nil
	return if c and c.values[1] then c.values[1][1] else nil
end

local function remember(key: string, read: () -> (number | string)?): string?
	local known = names[key]
	if known == nil then
		local name = read()
		if type(name) ~= "string" then
			return nil
		end
		known = name
		names[key] = known
	end
	return known
end

function Slayer.creature_name(creature: number): string?
	return remember(`creature {creature}`, function()
		return first(dbrow(TASKS.table, TASKS.id, creature), TASKS.name)
	end)
end

function Slayer.boss_name(boss: number): string?
	return remember(`boss {boss}`, function()
		local row = first(dbrow(BOSSES.table, BOSSES.id, boss), BOSSES.task)
		local bytes = if type(row) == "number" then Host.cache_file(CONFIG_INDEX, DBROW_ARCHIVE, row) else nil
		return first(if bytes then Cs2.dbrow(bytes) else nil, TASKS.name)
	end)
end

function Slayer.area_name(area: number): string?
	return remember(`area {area}`, function()
		return first(dbrow(AREAS.table, AREAS.id, area), AREAS.name)
	end)
end

function Slayer.master(name: string): Master?
	local wanted = string.lower(name)
	for _, master in ipairs(Slayer.MASTERS) do
		for _, known in ipairs(master.names) do
			if string.lower(known) == wanted then
				return master
			end
		end
	end
	return nil
end

function Slayer.last_master(): Master?
	local id = Varbits.get(Slayer.MASTER_VARBIT)
	for _, master in ipairs(Slayer.MASTERS) do
		if master.id == id then
			return master
		end
	end
	return nil
end

function Slayer.remaining(): number?
	return Varps.get(Varps.SLAYER_TASK_SIZE)
end

function Slayer.task(): Task?
	local left, creature = Slayer.remaining(), Varps.get(Varps.SLAYER_TASK_CREATURE)
	if left == nil or creature == nil or left <= 0 or creature <= 0 then
		return nil
	end
	local boss = creature == Slayer.BOSS_CREATURE
	local name = if boss then Slayer.boss_name(Varbits.get(Slayer.BOSS_VARBIT) or 0) else Slayer.creature_name(creature)
	local area = Varps.get(Varps.SLAYER_TASK_AREA) or 0
	return {
		creature = creature,
		name = name or `Creature {creature}`,
		left = left,
		assigned = Varps.get(Varps.SLAYER_TASK_ASSIGNED) or left,
		boss = boss,
		area = if area > 0 then Slayer.area_name(area) else nil,
		master = Slayer.last_master(),
	}
end

function Slayer.points(): number?
	return Varbits.get(Slayer.POINTS_VARBIT)
end

function Slayer.streak(): number?
	return Varbits.get(Slayer.STREAK_VARBIT)
end

function Slayer.wilderness_streak(): number?
	return Varbits.get(Slayer.WILDERNESS_STREAK_VARBIT)
end

function Slayer.can_use(master: Master): (boolean, string?)
	local me, level = Players.me(), Stats.real_level("Slayer")
	if me == nil or level == nil then
		return false, "the player's levels can't be read"
	end
	if me.combat_level < master.combat then
		return false, `{master.name} needs {master.combat} combat`
	end
	if level < master.slayer then
		return false, `{master.name} needs {master.slayer} Slayer`
	end
	if master.quest and not Quests.is_complete(master.quest) then
		return false, `{master.name} needs {master.quest}`
	end
	return true, nil
end

function Slayer.find(master: Master): Host.Npc?
	local here = Walker.position()
	if here == nil then
		return nil
	end
	for _, id in ipairs(master.npcs) do
		local npc = Npcs.nearest(id, here)
		if npc then
			return npc
		end
	end
	return nil
end

function Slayer.visit(master: Master, option: string?): (boolean, string?)
	local ok, why = Slayer.can_use(master)
	if not ok then
		return false, why
	end
	local tile = master.tile
	if not Walker.walk(tile, { near = Slayer.NEAR, plane = tile.plane }) then
		return false, `couldn't reach {master.name}`
	end
	if not Widgets.wait_for(function()
		return Slayer.find(master) ~= nil
	end, Slayer.ANSWER_MS, Slayer.POLL_MS) then
		return false, `{master.name} isn't there`
	end
	local npc = Slayer.find(master)
	if npc == nil or not Npcs.interact(npc, option or "Talk-to") then
		return false, `couldn't pick {option or "Talk-to"} on {master.name}`
	end
	return true, nil
end

function Slayer.contact(master: Master): (boolean, string?)
	local ok, why = Slayer.can_use(master)
	if not ok then
		return false, why
	end
	local picked, problem = AstralContact.contact(master.names)
	if not picked then
		return false, problem
	end
	if
		not Widgets.wait_for(function()
			return ChatOptions.contains_continue() or #(ChatOptions.get() or {}) > 0
		end, Slayer.ANSWER_MS, Slayer.POLL_MS)
	then
		return false, `{master.name} didn't answer`
	end
	return true, nil
end

local function finish_dialogue()
	while ChatOptions.contains_continue() do
		if not ChatOptions.continue_chat() then
			return
		end
		Random.sleep(200, 600)
	end
end

local function await_task(): (Task?, string?)
	local deadline = Host.time() + Slayer.ASSIGN_MS
	while Host.time() < deadline do
		local task = Slayer.task()
		if task then
			finish_dialogue()
			return task, nil
		end
		if Toplevel.is_open(Slayer.CHOICE_GROUP) then
			return nil, "the master offers a choice of tasks"
		end
		if ChatOptions.contains(Slayer.ASK) then
			ChatOptions.select(Slayer.ASK)
		elseif ChatOptions.contains_continue() then
			ChatOptions.continue_chat()
		end
		Random.sleep(200, 600)
	end
	return nil, "no task was assigned"
end

function Slayer.request_task(master: Master): (Task?, string?)
	if Slayer.remaining() == nil then
		return nil, "the task can't be read"
	end
	local current = Slayer.task()
	if current then
		return nil, `there are {current.left} {current.name} left to kill`
	end
	local reached, why = false, nil :: string?
	if AstralContact.can_cast() then
		reached, why = Slayer.contact(master)
		if not reached then
			Log.log("Slayer", `{why}, walking to {master.name} instead`)
		end
	end
	if not reached then
		reached, why = Slayer.visit(master, Slayer.ASSIGNMENT)
	end
	if not reached then
		return nil, why
	end
	return await_task()
end

return Slayer
