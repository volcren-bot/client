--!strict
local Host = require("@volcren/host")
local sleep = Host.sleep
local time = Host.time
local BankpinKeypad = require("@volcren/bankpin_keypad")
local Chartering = require("@volcren/chartering")
local Ferox = require("@volcren/ferox")
local GameState = require("@volcren/game_state")
local Log = require("@volcren/log")
local Random = require("@volcren/random")
local Widgets = require("@volcren/widgets")

type Transport = Host.Transport
type Loc = Host.Loc
type Tile = { read x: number, read y: number, read plane: number? }

local Transports = {}

Transports.ENABLED = true
Transports.MIN_SAVING_TICKS = 20
Transports.WALK_TICKS_PER_TILE = 0.6
Transports.CAST_SLACK_TICKS = 3
Transports.LAND_TIMEOUT_MS = 8000
Transports.SLOW_CAST_SLACK_MS = 3000
Transports.SLOW_CAST_START_MS = 3000
Transports.LAND_DISTANCE = 6
Transports.SETTLE_TIMEOUT_MS = 10000
Transports.RETRY_AFTER_MS = 5 * 60 * 1000
Transports.CHARTER_SLACK_TICKS = 6
Transports.CHARTER_SAIL_TIMEOUT_MS = 15000
Transports.GANGPLANK = "Gangplank"
Transports.CROSS_TIMEOUT_MS = 20000
Transports.ARRIVED_NEAR = 4
Transports.LINK_SLACK_TICKS = 2
Transports.LINK_TIMEOUT_MS = 8000
Transports.LINK_ARRIVED_NEAR = 1
Transports.PASSAGE_SLACK_TICKS = 3
Transports.LEVER_SLACK_TICKS = 3
Transports.LEVER_TIMEOUT_MS = 12000
Transports.LEVER_ARRIVED_NEAR = 2
Transports.LEVER_OBJECT_NEAR = 3
Transports.BALLOON_STORAGE = false
Transports.WILDERNESS = false
Transports.UNLOCKS = {
	UNLOCK_KARAMJA_ELITE = { varbit = 4566, at_least = 1 },
	UNLOCK_MOR_UL_REK = { varbit = 5646, at_least = 1 },
	UNLOCK_DRAGONTOOTH = true,
	UNLOCK_XERICS_HONOUR = true,
} :: { [string]: { varbit: number, at_least: number } | true }
Transports.UNLOCK_REFUSALS = {
	UNLOCK_XERICS_HONOUR = "The talisman does not have the power to take you there.",
} :: { [string]: string }
Transports.WORN_GROUPS = { "CROSSBOW", "MITH_GRAPPLE", "CLIMBING_BOOTS" }
Transports.PASS_ITEM = "SHANTAY_PASS"
Transports.PASS_GATES = { [4031] = 12, [41863] = 8 } :: { [number]: number }
Transports.PASS_COINS = 5
Transports.PASS_FREE_SLOTS = 1
Transports.PASS_OPTION = "Buy-pass"
Transports.PASS_TIMEOUT_MS = 10000
Transports.FALCON_GLOVES = { [10023] = true, [10024] = true } :: { [number]: boolean }
Transports.FALCONER = "Matthias"
Transports.FALCON_OPTION = "Quick-falcon"
Transports.FALCON_TIMEOUT_MS = 10000
Transports.GUARDS = {
	["Talk-to Haris 7985"] = { varbit = 6076, open = 1, option = "Can I go in?" },
} :: { [string]: { varbit: number, open: number, option: string } }
Transports.GUARD_RANGE = 12
Transports.GUARD_TIMEOUT_MS = 20000
Transports.GUARD_IDLE_MS = 6000
Transports.GUARD_ATTEMPTS = 5
Transports.HOUSE_SLACK_TICKS = 6
Transports.CANOE_SLACK_TICKS = 20
Transports.ATTEMPTS = 3
Transports.RETRY_PAUSE_MS = 1500
Transports.ABOARD_NEAR = 15
Transports.HUB_TIMEOUT_MS = 20000
Transports.RANDOM_TIMEOUT_MS = 10000
Transports.RIDE_SLACK_TICKS = 8
Transports.RIDE_TIMEOUT_MS = 45000
Transports.RIDE_POLL_MS = 200
Transports.RIDE_QUIET_MS = 8000
Transports.RIDE_VOYAGE_MS = 40000
Transports.RIDE_LAND_DISTANCE = 25
Transports.CARPET_POSE = 6936
Transports.CARPET_SILENT_MS = 8000
Transports.CARPET_BONUS_TICKS = 15
Transports.RIDE_SILENT_MS = 25000
Transports.TICKET_TIMEOUT_MS = 40000
Transports.TICKET_DONE_MS = 2500
Transports.TICKET_IDLE_MS = 8000
Transports.TICKET_STOPS = table.freeze({
	["2995,9835"] = "Ice Mountain",
	["2876,9868"] = "White Wolf Mountain",
	["3141,3504"] = "Grand Exchange",
}) :: { [string]: string }
Transports.RIDE_DOCK_PAUSE_MS = { 2500, 4000 }
Transports.RIDE_NPC_RANGE = 12
Transports.RIDE_NPC_LOOKS = 8
Transports.SHORTCUTS = true
Transports.SHORTCUT_MIN_SAVING_TILES = 10
Transports.WALK_CLIMBS = 30
Transports.VALID_FOR_MS = 20 * 1000
Transports.PLANE_CHANGE_TICKS = 4
Transports.CONFIRM_WALK_TILES = 64
Transports.CONFIRM_WALK_NEAR = 2
Transports.PLANNED_WALK_TILES = { min = 16, max = 400 }
Transports.PLANNED_WALK_SEARCHES = 20
Transports.INVENTORY = 93
Transports.WORN = 94
Transports.DOCK_NEAR = 3
Transports.ITEMS = true
Transports.ITEM_SLACK_TICKS = 3
Transports.ITEM_CHARGE_TICKS = 10
Transports.ITEM_TIMEOUT_MS = 12000
Transports.ITEM_DIALOGUE_MS = 2500
Transports.ITEM_SUBMENU_BASE = 0.7
Transports.ITEM_OPENERS = { "Rub", "Teleport", "Teleports", "Commune", "Break", "Operate" }
Transports.OTHER_OPTIONS = {
	["Kandarin Monastery"] = "Monastery Teleport",
	["Ardougne Farm"] = "Farm Teleport",
	["Feldip Hills"] = "Carnivorous chinchompas",
	["Tele to POH (Inside the house)"] = "Home",
} :: { [string]: string }
Transports.ITEM_NOT_TELEPORT = {
	"Wear",
	"Wield",
	"Use",
	"Drop",
	"Examine",
	"Check",
	"Check charges",
	"Check-charge",
	"Destroy",
	"Uncharge",
	"Toggle",
	"Remove",
	"Cancel",
	"Features",
	"Spellbook",
}
Transports.UNDERGROUND = 6400
Transports.PREFER_HOUSE_NEAR = 20
Transports.FAIRY_RING_WAY = "ardougne_cloak"
Transports.FAIRY_RING_WAYS = {
	ardougne_cloak = { "Ardougne cloak: Kandarin Monastery" },
	quest_cape = { "Quest point cape: Legends' Guild" },
	glory = { "Amulet of glory: Edgeville" },
	grand_exchange = { "Varrock Teleport: Grand Exchange" },
	passage = { "Necklace of passage: Wizards' Tower" },
} :: { [string]: { string } }
Transports.NOT_REPLACED_BY_HOUSE = { passages = true, gates = true, levers = true, house = true }

export type Options = {
	exclude: { [string]: boolean }?,
	min_saving_ticks: number?,
	on_step: ((Tile) -> boolean)?,
	shortcuts: boolean?,
	wilderness: boolean?,
	prefer_house: boolean?,
	held: { [number]: number }?,
}

export type Withdrawal = { id: number, quantity: number }

export type Choice = {
	kind: string,
	transport: Transport,
	id: string?,
	spell: string,
	option: string?,
	ticks: number,
	saved: number,
}

local function lib(path: string): any
	return (require :: any)(path)
end

local function gap(a: Tile, b: Tile): number
	return math.max(math.abs(a.x - b.x), math.abs(a.y - b.y))
end

local function within(a: Tile?, b: Tile, near: number): boolean
	return a ~= nil and a.plane == b.plane and gap(a, b) <= near
end

local function log_saving(what: string, choice: Choice)
	Log.log("Transports", `{what}: saves about {math.floor(choice.saved)} ticks`)
end

local function fail(id: string, why: string): boolean
	Log.log("Transports", `{id}: {why}`)
	return false
end

local rows_by_kind: { [string]: { Transport } }? = nil
local item_ids: { [string]: { number } } = {}
local item_worn: { [string]: { number } } = {}

local function rows_of(kind: string): { Transport }
	if rows_by_kind == nil then
		local data = Host.transports()
		if #data.transports == 0 then
			return {}
		end
		local grouped: { [string]: { Transport } } = {}
		for _, t in ipairs(data.transports) do
			local list = grouped[t.kind]
			if list == nil then
				list = {}
				grouped[t.kind] = list
			end
			table.insert(list, t)
		end
		for _, group in ipairs(data.items) do
			local name = string.upper(group.name)
			item_ids[name] = group.ids
			local worn: { number } = {}
			for _, list in { group.staves, group.offhands } do
				for _, id in ipairs(list) do
					table.insert(worn, id)
				end
			end
			item_worn[name] = worn
		end
		rows_by_kind = grouped
		Log.log("Transports", `{#data.transports} rows (data: {data.source})`)
	end
	return (rows_by_kind :: { [string]: { Transport } })[kind] or {}
end

function Transports.split(name: string): (string, string?)
	local base, option = string.match(name, "^(.-): (.+)$")
	if base then
		return base, option
	end
	base, option = string.match(name, "^(.-) %((.-)%)$")
	if base then
		return base, option
	end
	return name, nil
end

function Transports.wilderness_level(x: number, y: number): number
	if x >= 2944 and x < 3392 then
		if y >= 3523 and y < 3968 then
			return (y - 3520) // 8 + 1
		elseif y >= 9918 and y < 10368 then
			return (y - 9920) // 8 + 1
		end
	end
	return 0
end

type Check = {
	levels: { [string]: number }?,
	here_wild: number,
	into_wild: boolean,
	goal_in_ferox: boolean?,
	vars: { [number]: number | boolean },
	quests: { [string]: boolean },
	held: { [number]: number }?,
	worn: { [number]: boolean }?,
	carpets_free: boolean?,
}

local function new_check(from: Tile?, into_wild: boolean?): Check
	return {
		levels = Transports.levels(),
		here_wild = if from then Transports.wilderness_level(from.x, from.y) else 0,
		into_wild = into_wild == true,
		vars = {},
		quests = {},
	}
end

local guard_opens: (varbit: number, c: Check) -> number?

local function holds(t: Transport, c: Check): boolean
	for _, list in { t.varbits, t.varps } do
		local is_varp = list == t.varps
		for _, clause in ipairs(list) do
			local key = clause.id * 2 + (if is_varp then 1 else 0)
			local known = c.vars[key]
			if known == nil then
				known = (if is_varp then Host.varp(clause.id) else guard_opens(clause.id, c) or Host.varbit(clause.id))
					or false
				c.vars[key] = known :: any
			end
			if known == false then
				return false
			end
			local value = known :: number
			local ok = if clause.op == "="
				then value == clause.value
				elseif clause.op == ">" then value > clause.value
				elseif clause.op == "<" then value < clause.value
				elseif clause.op == "&" then bit32.band(value, clause.value) == clause.value
				elseif clause.op == "@" then Host.unix_time() / 60 - value >= clause.value
				else false
			if not ok then
				return false
			end
		end
	end
	return true
end

function Transports.levels(real_only: boolean?): { [string]: number }?
	local skills = Host.game_state().skills
	if skills == nil then
		return nil
	end
	local levels: { [string]: number } = {}
	local real: { [string]: number } = {}
	local total = 0
	for _, skill in ipairs(skills) do
		local name = string.lower(skill.name)
		levels[name] = if real_only then skill.real_level else skill.level
		real[name] = skill.real_level
		total += skill.real_level
	end
	levels.total = total
	local function r(name: string): number
		return real[name] or 1
	end
	local base = 0.25 * (r("defence") + r("hitpoints") + math.floor(r("prayer") / 2))
	local melee = 0.325 * (r("attack") + r("strength"))
	local ranged = 0.325 * math.floor(r("ranged") * 1.5)
	local magic = 0.325 * math.floor(r("magic") * 1.5)
	levels.combat = math.floor(base + math.max(melee, ranged, magic))
	return levels
end

local warned_skills: { [string]: boolean } = {}

function Transports.skills_met(t: Transport, levels: { [string]: number }?): boolean
	if #t.skills == 0 then
		return true
	end
	local have = levels or Transports.levels()
	if have == nil then
		return false
	end
	for _, need in ipairs(t.skills) do
		local name = string.lower(need.name)
		local level = have[name]
		if level == nil then
			if not warned_skills[name] then
				warned_skills[name] = true
				Log.log("Transports", `unknown skill "{need.name}" in the data: those transports are skipped`)
			end
			return false
		end
		if level < need.level then
			return false
		end
	end
	return true
end

local function ids_of(name: string): { number }?
	local number = tonumber(name)
	if number ~= nil then
		return { number }
	end
	rows_of("")
	return item_ids[string.upper(name)]
end

local warned_items: { [string]: boolean } = {}

type ItemToken = { text: string, ids: { number }?, worn: { number }?, quantity: number }

local parsed_items: { [string]: { { ItemToken } } } = {}

local function parse_items(cell: string): { { ItemToken } }
	local kept = parsed_items[cell]
	if kept ~= nil then
		return kept
	end
	local text = string.upper((string.gsub(cell, "%s", "")))
	text = string.gsub(string.gsub(text, "&&", "&"), "||", "|")
	local alternatives: { { ItemToken } } = {}
	for alternative in string.gmatch(text, "[^|]+") do
		local tokens: { ItemToken } = {}
		for token in string.gmatch(alternative, "[^&]+") do
			local name, quantity = string.match(token, "^([%w_]+)=(%d+)$")
			local countable = name ~= nil and string.sub(name, 1, 7) ~= "UNLOCK_" and string.sub(name, -4) ~= "SLOT"
			table.insert(tokens, {
				text = token,
				ids = if countable then ids_of(name :: string) else nil,
				worn = if countable then item_worn[string.upper(name :: string)] else nil,
				quantity = tonumber(quantity) or 0,
			})
		end
		table.insert(alternatives, tokens)
	end
	if rows_by_kind ~= nil then
		parsed_items[cell] = alternatives
	end
	return alternatives
end

local function held_counts(): ({ [number]: number }, boolean)
	local counts: { [number]: number } = {}
	for _, container in { Transports.INVENTORY, Transports.WORN } do
		for _, item in ipairs(Host.item_container(container) or {}) do
			if item.id > 0 then
				counts[item.id] = (counts[item.id] or 0) + math.max(item.quantity, 1)
			end
		end
	end
	local Runepouch = lib("@volcren/runepouch")
	if not Runepouch.held() then
		return counts, true
	end
	local runes: { { id: number, quantity: number } }? = Runepouch.runes()
	for _, rune in ipairs(runes or {}) do
		counts[rune.id] = (counts[rune.id] or 0) + rune.quantity
	end
	return counts, runes ~= nil
end

local function worn_now(): { [number]: boolean }
	local worn: { [number]: boolean } = {}
	for _, item in ipairs(Host.item_container(Transports.WORN) or {}) do
		if item.id > 0 then
			worn[item.id] = true
		end
	end
	return worn
end

local function wears(token: ItemToken, worn: { [number]: boolean }): boolean
	for _, id in ipairs(token.worn or {}) do
		if worn[id] then
			return true
		end
	end
	return false
end

local function count_of(have: { [number]: number }, ids: { number }): number
	local count = 0
	for _, id in ipairs(ids) do
		count += have[id] or 0
	end
	return count
end

type Note = { text: string, varp: boolean, id: number, value: number, items: string }

local notes: { [string]: Note | false } = {}
local warned_notes: { [string]: boolean } = {}

local function read_note(text: string): Note?
	local kept = notes[text]
	if kept ~= nil then
		return kept or nil
	end
	local kind, id, value, items = string.match(text, "(%a+):(%d+)=(%d+)%?([%w_=&|]+)")
	local note: Note? = nil
	if kind == "varbit" or kind == "varplayer" then
		note = {
			text = text,
			varp = kind == "varplayer",
			id = tonumber(id) :: number,
			value = tonumber(value) :: number,
			items = items :: string,
		}
	end
	notes[text] = note or false
	return note
end

local function note_passed(note: Note): boolean
	local now = if note.varp then Host.varp(note.id) else Host.varbit(note.id)
	return now ~= nil and now > note.value
end

local function warn_note(text: string)
	if text ~= "" and not warned_notes[text] then
		warned_notes[text] = true
		Log.log("Transports", `can't read what "{text}" asks: the ways under it are left out`)
	end
end

local refused_unlocks: { [string]: boolean } = {}

local function unlocked(token: ItemToken): boolean?
	local key = string.match(token.text, "^[%w_]+") or ""
	local unlock = Transports.UNLOCKS[key]
	if unlock == nil then
		return nil
	end
	if unlock == true then
		return not refused_unlocks[key]
	end
	local now = Host.varbit(unlock.varbit)
	return now ~= nil and now >= unlock.at_least
end

function Transports.items_met(t: Transport, counts: { [number]: number }?, worn: { [number]: boolean }?): boolean
	if t.items == "" then
		return true
	end
	local note = if (t.note or "") ~= "" then read_note(t.note :: string) else nil
	if note ~= nil and note.items == t.items and note_passed(note) then
		return true
	end
	local have = counts or held_counts()
	local wearing = worn
	for _, tokens in ipairs(parse_items(t.items)) do
		local all = true
		for _, token in ipairs(tokens) do
			local ids = token.ids
			local unlock = if ids == nil then unlocked(token) else nil
			if unlock == false then
				all = false
				break
			elseif unlock == true then
				continue
			end
			if ids == nil then
				if not warned_items[token.text] then
					warned_items[token.text] = true
					Log.log("Transports", `can't check the item "{token.text}": transports that need it are skipped`)
				end
				all = false
				break
			end
			if token.worn ~= nil and #token.worn > 0 then
				wearing = wearing or worn_now()
				if wears(token, wearing :: { [number]: boolean }) then
					continue
				end
			end
			if count_of(have, ids) < token.quantity then
				all = false
				break
			end
		end
		if all then
			return true
		end
	end
	return false
end

function Transports.quests_done(t: Transport, known: { [string]: boolean }?): boolean
	if #t.quests == 0 then
		return true
	end
	local Journal = lib("@volcren/journal")
	for _, name in ipairs(t.quests) do
		local done = known and known[name]
		if done == nil then
			done = Journal.is_quest_complete(name)
			if known then
				known[name] = done
			end
		end
		if not done then
			return false
		end
	end
	return true
end

function Transports.walk_ticks(a: Tile, b: Tile): number
	return gap(a, b) * Transports.WALK_TICKS_PER_TILE
end

local function held(c: Check): { [number]: number }
	local counts = c.held
	if counts == nil then
		counts = held_counts()
		c.held = counts
	end
	return counts :: { [number]: number }
end

local function items_ok(t: Transport, c: Check): boolean
	if c.worn == nil then
		c.worn = worn_now()
	end
	return Transports.items_met(t, held(c), c.worn)
end

local function row_ok(t: Transport, c: Check): boolean
	return holds(t, c) and Transports.skills_met(t, c.levels) and Transports.quests_done(t, c.quests) and items_ok(t, c)
end

local guard_inside: { [string]: string }? = nil
local guard_fails: { [string]: number } = {}
local guards_shut = 0

local function guard_shut(menu: string): boolean
	return (guard_fails[menu] or 0) >= Transports.GUARD_ATTEMPTS
end

local function guarded_tiles(): { [string]: string }
	if guard_inside == nil then
		local inside: { [string]: string } = {}
		for _, t in ipairs(rows_of("link_gated")) do
			local d = t.destination
			if Transports.GUARDS[t.menu] ~= nil and d then
				inside[`{d.x},{d.y},{d.plane}`] = t.menu
			end
		end
		guard_inside = inside
	end
	return guard_inside :: { [string]: string }
end

local function guard_let_in(menu: string, c: Check): boolean
	if guard_shut(menu) then
		return false
	end
	for _, t in ipairs(rows_of("link_gated")) do
		if t.menu == menu then
			return Transports.skills_met(t, c.levels) and Transports.quests_done(t, c.quests)
		end
	end
	return false
end

guard_opens = function(varbit: number, c: Check): number?
	for menu, guard in Transports.GUARDS do
		if guard.varbit == varbit and guard_let_in(menu, c) then
			return guard.open
		end
	end
	return nil
end

function Transports.locked_guard_at(tile: Tile): string?
	local menu = guarded_tiles()[`{tile.x},{tile.y},{tile.plane or 0}`]
	if menu == nil then
		return nil
	end
	local guard = Transports.GUARDS[menu]
	return if Host.varbit(guard.varbit) == guard.open then nil else menu
end

function Transports.locked_guard(from: Tile, to: Tile): string?
	local menu = Transports.locked_guard_at(to)
	return if menu ~= nil and Transports.locked_guard_at(from) ~= menu then menu else nil
end

local talk_to_guard: (menu: string) -> boolean

function Transports.talk_to_guard(menu: string): boolean
	if guard_shut(menu) then
		return fail(menu, "left out for this run")
	end
	if talk_to_guard(menu) then
		return true
	end
	guard_fails[menu] = (guard_fails[menu] or 0) + 1
	if guard_shut(menu) then
		guards_shut += 1
		Log.log(
			"Transports",
			`{menu}: failed {Transports.GUARD_ATTEMPTS} times, the area behind it is left out for this run`
		)
	end
	return false
end

talk_to_guard = function(menu: string): boolean
	local guard = Transports.GUARDS[menu]
	local id = tonumber(string.match(menu, "(%d+)%s*$"))
	if guard == nil or id == nil then
		return fail(menu, "isn't a guard")
	end
	if Host.varbit(guard.varbit) == guard.open then
		return true
	end
	local Player = lib("@volcren/player")
	local Npcs = lib("@volcren/npcs")
	local ChatOptions = lib("@volcren/chat_options")
	local me = Player.position()
	if me == nil then
		return false
	end
	local npc: Host.Npc? = Npcs.nearest(id, me)
	if npc == nil or Npcs.distance(npc, me) > Transports.GUARD_RANGE then
		return fail(menu, "the guard isn't near")
	end
	local deadline = time() + Transports.GUARD_TIMEOUT_MS
	while ChatOptions.contains_continue() and time() < deadline do
		ChatOptions.continue_chat()
		sleep(Transports.RIDE_POLL_MS)
	end
	if not Npcs.interact(npc, "Talk-to") then
		return fail(menu, "couldn't talk to the guard")
	end
	local idle_since = time()
	while time() < deadline do
		if Host.varbit(guard.varbit) == guard.open then
			while ChatOptions.contains_continue() and time() < deadline do
				ChatOptions.continue_chat()
				sleep(Transports.RIDE_POLL_MS)
			end
			Log.log("Transports", `{menu}: let in`)
			return true
		end
		local choices: { { text: string } }? = ChatOptions.get()
		if choices ~= nil and #choices > 0 then
			idle_since = time()
			if ChatOptions.find(guard.option) == nil then
				return fail(menu, `the guard offers {ChatOptions.to_string(choices) or "?"}`)
			end
			ChatOptions.select(guard.option)
		elseif ChatOptions.contains_continue() then
			idle_since = time()
			ChatOptions.continue_chat()
		elseif time() - idle_since > Transports.GUARD_IDLE_MS then
			return fail(menu, "the dialogue ended without letting you in")
		end
		sleep(Transports.RIDE_POLL_MS)
	end
	return fail(menu, "timed out")
end

local failed: { [string]: number } = {}

local no_canoe_axe: string? = nil

local function axes_held(have: { [number]: number }): string
	local ids: { string } = {}
	for _, id in ipairs(ids_of("AXE") or {}) do
		if (have[id] or 0) > 0 then
			table.insert(ids, tostring(id))
		end
	end
	return table.concat(ids, ",")
end

local house_missing: { [string]: boolean } = {}

local function is_house(tile: { x: number, y: number }): boolean
	return lib("@volcren/house").is_tile(tile)
end

local HOUSE_SPELL = "Teleport to House"

local function spell_and_option(t: Transport): (string, string?)
	local spell, option = Transports.split(t.name)
	if spell == HOUSE_SPELL and t.destination ~= nil then
		return spell, if is_house(t.destination) then "Cast" else "Outside"
	end
	return spell, option
end

local function not_failed(id: string): boolean
	local at = failed[id]
	return at == nil or time() - at > Transports.RETRY_AFTER_MS
end

type Gated = {
	keys: { string },
	by_ends: { [string]: { Transport } },
	at: number,
	guards_shut: number,
}
local gated_rows: { [boolean]: Gated } = {}
local gated_for_held: { held: { [number]: number }, on: boolean, made: Gated }? = nil

local function turned_off(): { [string]: boolean }
	local off: { [string]: boolean } = {}
	local account = Host.account_settings()
	for _, name in ipairs(if account then account.off else {}) do
		off[name] = true
	end
	return off
end

function Transports.is_enabled(name: string): boolean
	return not turned_off()[name]
end

function Transports.require_enabled(name: string)
	if not Transports.is_enabled(name) then
		error(
			`this script needs the transport type "{name}", which is turned off for this account in the game's Account Settings panel`
		)
	end
end

local function fairy_ring_way(): string
	local account = Host.account_settings()
	local chosen = if account then account.fairy_ring else nil
	return if chosen == nil or chosen == "" then Transports.FAIRY_RING_WAY else chosen
end

local function leads_to_ring(way: string, t: Transport): boolean
	if way == "house" then
		return t.origin == nil
			and is_house(t.destination :: Host.TransportTile)
			and lib("@volcren/house").seen("fairy_ring") == true
	end
	local names = Transports.FAIRY_RING_WAYS[way]
	return names ~= nil and table.find(names, t.name) ~= nil
end

local note_ok: (t: Transport, c: Check) -> boolean

local function needs_worn(t: Transport): boolean
	for _, group in ipairs(Transports.WORN_GROUPS) do
		if string.find(t.items, group, 1, true) ~= nil then
			return true
		end
	end
	return false
end

local function pass_gate(t: Transport): number?
	return tonumber(string.match(t.menu, "(%d+)%s*$"))
end

local function needs_pass(t: Transport): boolean
	return string.find(t.items, Transports.PASS_ITEM, 1, true) ~= nil
end

local function holds_pass(have: { [number]: number }): boolean
	return count_of(have, ids_of(Transports.PASS_ITEM) or {}) > 0
end

local function desert_elite(): boolean
	return lib("@volcren/diaries").tier("desert", "elite") == true
end

local function can_buy_pass(t: Transport, c: Check): boolean
	if Transports.PASS_GATES[pass_gate(t) or 0] == nil then
		return false
	end
	local coins = count_of(held(c), ids_of("COINS") or {})
	return coins >= Transports.PASS_COINS
		and (
			coins == Transports.PASS_COINS
			or (lib("@volcren/inventory").free_slots() or 0) >= Transports.PASS_FREE_SLOTS
		)
end

local function pass_row_ok(t: Transport, c: Check): boolean
	return holds(t, c)
		and Transports.skills_met(t, c.levels)
		and Transports.quests_done(t, c.quests)
		and (desert_elite() or holds_pass(held(c)) or can_buy_pass(t, c))
end

local function gated(shortcuts: boolean?, held_items: { [number]: number }?): Gated
	local on = (if shortcuts ~= nil then shortcuts else Transports.SHORTCUTS) and not turned_off().shortcuts
	local kept = gated_rows[on]
	if
		held_items == nil
		and kept ~= nil
		and time() - kept.at < Transports.VALID_FOR_MS
		and kept.guards_shut == guards_shut
	then
		return kept
	end
	local planned = gated_for_held
	if
		held_items ~= nil
		and planned ~= nil
		and planned.held == held_items
		and planned.on == on
		and planned.made.guards_shut == guards_shut
	then
		return planned.made
	end
	local c = new_check()
	c.held = held_items
	local keys: { string } = {}
	local by_ends: { [string]: { Transport } } = {}
	local function allow(t: Transport)
		local o, d = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
		local ends = `{o.x},{o.y},{o.plane}>{d.x},{d.y},{d.plane}`
		by_ends[ends] = by_ends[ends] or {}
		table.insert(by_ends[ends], t)
	end
	for _, kind in { "climb_gated", "link_gated" } do
		for _, t in ipairs(rows_of(kind)) do
			local ok = if needs_pass(t) then pass_row_ok(t, c) else row_ok(t, c)
			if ok and note_ok(t, c) and not guard_shut(t.menu) then
				allow(t)
			end
		end
	end
	if on then
		local real = new_check()
		real.levels = Transports.levels(true)
		real.vars, real.quests, real.held = c.vars, c.quests, c.held
		for _, t in ipairs(rows_of("shortcut_gated")) do
			local o, d = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
			if
				Transports.wilderness_level(o.x, o.y) == 0
				and Transports.wilderness_level(d.x, d.y) == 0
				and row_ok(t, real)
			then
				allow(t)
			end
		end
	end
	for ends, rows in by_ends do
		local plain: { Transport } = {}
		for _, t in ipairs(rows) do
			if not needs_worn(t) then
				table.insert(plain, t)
			end
		end
		local used = if #plain > 0 then plain else rows
		by_ends[ends] = used
		for _, t in ipairs(used) do
			table.insert(keys, `{ends}|{t.menu}`)
		end
	end
	local made = { keys = keys, by_ends = by_ends, at = time(), guards_shut = guards_shut }
	if held_items == nil then
		gated_rows[on] = made
	else
		gated_for_held = { held = held_items, on = on, made = made }
	end
	return made
end

function Transports.allowed_climbs(options: { shortcuts: boolean? }?): { string }
	return gated(options and options.shortcuts).keys
end

local function tile_key(x: number, y: number, plane: number): number
	return x * 65536 + y * 4 + plane
end

type Route = {
	kind: string,
	transport: Transport,
	id: string,
	group: string,
	name: string,
	slack: number,
	spell: string,
	option: string?,
	setting: string?,
}

type Family = {
	kinds: { string },
	build: (t: Transport) -> Route?,
	usable: (route: Route, c: Check) -> boolean,
	routes: { Route }?,
}

local function both_ends(t: Transport): boolean
	return t.origin ~= nil and t.destination ~= nil
end

local function ends_id(prefix: string, t: Transport): string
	local o, d = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
	return `{prefix} {o.x},{o.y} {d.x},{d.y}`
end

local function menu_id(prefix: string, t: Transport): string
	return `{ends_id(prefix, t)} {t.menu}`
end

local function lands_only(t: Transport): boolean
	return t.origin == nil and t.destination ~= nil
end

local function wild_allowed(o: Host.TransportTile?, to: Host.TransportTile, c: Check): boolean
	if c.into_wild then
		return true
	end
	if c.goal_in_ferox and Ferox.contains(to.x, to.y) and (o == nil or Transports.wilderness_level(o.x, o.y) == 0) then
		return true
	end
	local to_wild = Transports.wilderness_level(to.x, to.y) > 0
	local from_wild = o ~= nil and Transports.wilderness_level(o.x, o.y) > 0
	if c.here_wild == 0 then
		return not to_wild and not from_wild
	end
	return not to_wild or o == nil or from_wild
end

local function safe(t: Transport, c: Check): boolean
	return wild_allowed(t.origin, t.destination :: Host.TransportTile, c) and c.here_wild <= (t.wilderness or 20)
end

local function gate_open(t: Transport, c: Check): boolean
	local note = read_note(t.note or "")
	if note == nil then
		warn_note(t.note or "")
		return (t.note or "") == "" and items_ok(t, c)
	end
	return note_passed(note) or items_ok({ items = note.items } :: any, c)
end

local note_named: { [string]: boolean } = {}

local function some_row_names(note: Note): boolean
	local known = note_named[note.text]
	if known ~= nil then
		return known
	end
	local named = false
	for _, kind in { "climb_gated", "link_gated", "transports" } do
		for _, t in ipairs(rows_of(kind)) do
			if t.note == note.text and t.items == note.items then
				named = true
			end
		end
	end
	note_named[note.text] = named
	return named
end

note_ok = function(t: Transport, c: Check): boolean
	if (t.note or "") == "" then
		return true
	end
	local note = read_note(t.note :: string)
	if note == nil then
		warn_note(t.note :: string)
		return false
	end
	if note_passed(note) or some_row_names(note) then
		return true
	end
	return items_ok({ items = note.items } :: any, c)
end

local function safe_row(route: Route, c: Check): boolean
	return safe(route.transport, c) and row_ok(route.transport, c)
end

local FAMILIES: { Family } = {
	{
		kinds = { "teleportation_spells", "teleportation_spells_home" },
		build = function(t: Transport): Route?
			if not lands_only(t) then
				return nil
			end
			local spell, option = spell_and_option(t)
			return {
				kind = "spell",
				setting = if t.kind == "teleportation_spells_home" then "home_teleports" else nil,
				transport = t,
				id = t.name,
				group = "spells",
				name = spell,
				slack = Transports.CAST_SLACK_TICKS,
				spell = spell,
				option = option,
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local t = route.transport
			if not safe(t, c) or not holds(t, c) or not Transports.skills_met(t, c.levels) then
				return false
			end
			return lib("@volcren/magic").spell(route.spell) ~= nil
				and items_ok(t, c)
				and Transports.quests_done(t, c.quests)
		end,
	},
	{
		kinds = { "teleportation_minigames" },
		build = function(t: Transport): Route?
			if not lands_only(t) then
				return nil
			end
			local spell, option = Transports.split(t.name)
			local name = string.gsub(spell, "%s*Minigame Teleport$", "")
			return {
				kind = "minigame",
				transport = t,
				id = t.name,
				group = "minigames",
				name = name,
				slack = Transports.CAST_SLACK_TICKS,
				spell = name,
				option = if option ~= nil then string.match(option, "^%d+%.%s*(.+)$") or option else nil,
			}
		end,
		usable = safe_row,
	},
	{
		kinds = { "teleportation_items" },
		build = function(t: Transport): Route?
			if not lands_only(t) then
				return nil
			end
			local item, label = Transports.split(t.name)
			if string.find(t.items, "%d+=%d+") == nil then
				return nil
			end
			return {
				kind = if item == "Master scroll book" then "scroll_book" else "item",
				setting = if item == "Master scroll book" then "scroll_book" else nil,
				transport = t,
				id = t.name,
				group = "items",
				name = item,
				slack = Transports.ITEM_SLACK_TICKS + (if t.consumable then Transports.ITEM_CHARGE_TICKS else 0),
				spell = item,
				option = label,
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local t = route.transport
			return Transports.ITEMS and safe(t, c) and row_ok(t, c)
		end,
	},
	{
		kinds = { "quetzal_whistle" },
		build = function(t: Transport): Route?
			if not lands_only(t) then
				return nil
			end
			local item, label = Transports.split(t.name)
			return {
				kind = "quetzal_whistle",
				setting = "quetzal_whistle",
				transport = t,
				id = item,
				group = "items",
				name = item,
				slack = Transports.ITEM_SLACK_TICKS + Transports.ITEM_CHARGE_TICKS,
				spell = item,
				option = label,
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local t = route.transport
			return Transports.ITEMS
				and safe(t, c)
				and row_ok(t, c)
				and route.option ~= nil
				and lib("@volcren/quetzal").is_built(route.option)
		end,
	},
	{
		kinds = { "charter_ships" },
		build = function(t: Transport): Route?
			local label = string.match(t.name, "^%w+:%s*(.+)$")
			if not both_ends(t) or label == nil then
				return nil
			end
			local o = t.origin :: Host.TransportTile
			return {
				kind = "charter",
				transport = t,
				id = `charter {o.x},{o.y} {label}`,
				group = "charter",
				name = label,
				slack = Transports.CHARTER_SLACK_TICKS,
				spell = "",
			}
		end,
		usable = safe_row,
	},
	{
		kinds = { "boats", "ships", "minecarts" },
		build = function(t: Transport): Route?
			if not both_ends(t) then
				return nil
			end
			return {
				kind = "ride",
				transport = t,
				id = menu_id("ride", t),
				group = "ride",
				name = if t.name ~= "" then t.name else (string.gsub(t.menu, "%s*%d+%s*$", "")),
				slack = Transports.RIDE_SLACK_TICKS,
				spell = "",
			}
		end,
		usable = safe_row,
	},
	{
		kinds = { "magic_carpets" },
		build = function(t: Transport): Route?
			if not both_ends(t) then
				return nil
			end
			return {
				kind = "ride",
				transport = t,
				id = menu_id("ride", t),
				group = "ride",
				setting = "magic_carpets",
				name = t.name,
				slack = -Transports.CARPET_BONUS_TICKS,
				spell = "",
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local t = route.transport
			if not safe(t, c) or not holds(t, c) or not Transports.quests_done(t, c.quests) then
				return false
			end
			if items_ok(t, c) then
				return true
			end
			if c.carpets_free == nil then
				c.carpets_free = lib("@volcren/diaries").tier("desert", "hard") == true
			end
			return c.carpets_free == true
		end,
	},
	{
		kinds = { "teleportation_portals" },
		build = function(t: Transport): Route?
			if not both_ends(t) or string.find(t.menu, "Free-for-all", 1, true) ~= nil then
				return nil
			end
			local home = string.sub(t.menu, 1, 5) == "Home "
			return {
				kind = if home and is_house(t.origin :: Host.TransportTile) then "house_exit" else "ride",
				transport = t,
				id = menu_id("ride", t),
				group = if home then "house" else "portals",
				name = t.name,
				slack = Transports.PASSAGE_SLACK_TICKS,
				spell = "",
			}
		end,
		usable = safe_row,
	},
	{
		kinds = { "teleportation_portals_poh", "teleportation_boxes" },
		build = function(t: Transport): Route?
			if not both_ends(t) or not is_house(t.origin :: Host.TransportTile) then
				return nil
			end
			local furniture: string? = nil
			if t.kind == "teleportation_portals_poh" then
				furniture = if string.sub(t.menu, 1, 13) ~= "Enter Respawn" then "nexus" else nil
			else
				for _, kind in { "box", "glory", "cape", "talisman", "digsite" } do
					local name = lib("@volcren/house").FURNITURE[kind][1]
					if string.find(t.menu, name, 1, true) ~= nil then
						furniture = kind
					end
				end
			end
			if furniture == nil or string.find(t.name, "Corporeal", 1, true) ~= nil then
				return nil
			end
			local label = string.gsub(string.gsub(t.name, "^%w+:%s*", ""), " Portal$", "")
			return {
				kind = "house",
				transport = t,
				id = `house {furniture} {label}`,
				group = "house",
				name = label,
				slack = Transports.HOUSE_SLACK_TICKS,
				spell = furniture,
				option = label,
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local offered = false
			for _, by in ipairs(lib("@volcren/house").offers(route.option :: string)) do
				offered = offered or by == route.spell
			end
			return offered and safe(route.transport, c) and row_ok(route.transport, c) and not house_missing[route.id]
		end,
	},
	{
		kinds = { "canoes" },
		build = function(t: Transport): Route?
			if not both_ends(t) then
				return nil
			end
			return {
				kind = "canoe",
				transport = t,
				id = ends_id("canoe", t),
				group = "canoes",
				name = t.name,
				slack = Transports.CANOE_SLACK_TICKS,
				spell = "",
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local t = route.transport
			if not safe(t, c) or not holds(t, c) or not Transports.skills_met(t, c.levels) then
				return false
			end
			if no_canoe_axe ~= nil and axes_held(held(c)) ~= no_canoe_axe then
				no_canoe_axe = nil
			end
			return no_canoe_axe == nil
		end,
	},
	{
		kinds = { "transports", "agility_shortcuts" },
		build = function(t: Transport): Route?
			if not both_ends(t) then
				return nil
			end
			if string.match(t.menu, "^Use .- %-> ") ~= nil then
				return {
					kind = "item_on",
					transport = t,
					id = menu_id("item_on", t),
					group = "passages",
					setting = if t.kind == "agility_shortcuts" then "shortcuts" else nil,
					name = t.name,
					slack = Transports.PASSAGE_SLACK_TICKS,
					spell = "",
				}
			end
			if string.sub(t.menu, 1, 8) ~= "Pay-toll" then
				return {
					kind = "ride",
					transport = t,
					id = menu_id("ride", t),
					group = "passages",
					name = t.name,
					slack = Transports.PASSAGE_SLACK_TICKS,
					spell = "",
				}
			end
			return {
				kind = "link",
				transport = t,
				id = ends_id("link", t),
				group = "gates",
				name = "gates",
				slack = Transports.LINK_SLACK_TICKS,
				spell = "",
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local t = route.transport
			if route.kind == "item_on" then
				local item = string.match(t.menu, "^Use (.-) %-> ") or ""
				local ids = ids_of(item)
				if ids == nil then
					return false
				end
				return count_of(held(c), ids) > 0 and safe(t, c) and row_ok(t, c) and note_ok(t, c)
			end
			if route.kind == "ride" then
				return safe(t, c) and row_ok(t, c) and note_ok(t, c)
			end
			return Transports.skills_met(t, c.levels) and Transports.quests_done(t, c.quests) and gate_open(t, c)
		end,
	},
	{
		kinds = { "teleportation_levers" },
		build = function(t: Transport): Route?
			if not both_ends(t) then
				return nil
			end
			return {
				kind = "lever",
				transport = t,
				id = ends_id("lever", t),
				group = "levers",
				name = "levers",
				slack = Transports.LEVER_SLACK_TICKS,
				spell = "",
			}
		end,
		usable = function(route: Route, c: Check): boolean
			local t = route.transport
			return wild_allowed(t.origin, t.destination :: Host.TransportTile, c) and row_ok(t, c)
		end,
	},
}

local function routes_of(family: Family): { Route }
	if family.routes then
		return family.routes
	end
	local found: { Route } = {}
	for _, kind in ipairs(family.kinds) do
		for _, t in ipairs(rows_of(kind)) do
			local route = family.build(t)
			if route then
				table.insert(found, route)
			end
		end
	end
	if #found > 0 then
		family.routes = found
	end
	return found
end

type Hub = {
	kind: string,
	module: string,
	radius: number,
	slack: number,
	label: (name: string) -> string?,
	object_start: boolean?,
	gate: (() -> (boolean, string?))?,
	random: (() -> boolean)?,
	end_usable: ((m: any, label: string) -> boolean)?,
	items: ((m: any, label: string) -> string?)?,
	consumable: boolean?,
	furniture: string?,
	go: (m: any, label: string, at: Loc?, random: boolean?) -> (boolean, string?, boolean?),
}

local function prefers_quick(): boolean
	local Biometrics = lib("@volcren/biometrics")
	local p = Transports.ITEM_SUBMENU_BASE
		+ (1 - Transports.ITEM_SUBMENU_BASE) * Biometrics.get_probability(Biometrics.CHOOSEOPTION)
	return Random.chance(p)
end

local function numbered_name(name: string): string?
	local label = string.match(name, "^%d+:%s*(.+)$") or string.match(name, "^%a:%s*(.+)$") or name
	return if label ~= "" then label else nil
end

local function pick_from_list(m: any, label: string): (boolean, string?, boolean?)
	if not m.open(nil, false) then
		return false, "the list didn't open", nil
	end
	if m.select(label) == nil then
		m.close()
		return false, `{label} isn't in the list`, nil
	end
	return true, nil, nil
end

local HUBS: { Hub } = {
	{
		kind = "quetzals",
		module = "@volcren/quetzal",
		radius = 5,
		slack = 8,
		label = numbered_name,
		end_usable = function(m: any, label: string): boolean
			return m.is_built(label)
		end,
		go = function(m: any, label: string): (boolean, string?, boolean?)
			if m.is_last(label) and prefers_quick() then
				return m.fly_last(nil, false), "couldn't take Last-destination", nil
			end
			if not m.open(nil, false) then
				return false, "the map didn't open", nil
			end
			if not m.select(label) then
				m.close()
				return false, `{label} isn't on the map`, nil
			end
			return true, nil, nil
		end,
	},
	{
		kind = "spirit_trees",
		module = "@volcren/spirittree",
		object_start = true,
		furniture = "spirit_tree",
		radius = 5,
		slack = 0,
		label = numbered_name,
		go = function(m: any, label: string, at: Loc?): (boolean, string?, boolean?)
			if not m.open(at, at ~= nil) then
				return false, "the list didn't open", nil
			end
			local place = m.find(label)
			if place == nil or not place.available then
				m.close()
				return false, `{label} isn't unlocked`, nil
			end
			if m.select(label) == nil then
				m.close()
				return false, `{label} couldn't be chosen`, nil
			end
			return true, nil, nil
		end,
	},
	{
		kind = "minecarts",
		module = "@volcren/minecart",
		radius = 5,
		slack = 8,
		label = numbered_name,
		go = pick_from_list,
	},
	{
		kind = "wilderness_obelisks",
		module = "@volcren/obelisk",
		radius = 6,
		slack = 12,
		label = numbered_name,
		random = function(): boolean
			return lib("@volcren/diaries").tier("wilderness", "hard") ~= true
		end,
		go = function(m: any, label: string, _at: Loc?, random: boolean?): (boolean, string?, boolean?)
			if random then
				return m.activate(), "couldn't activate it and get on the grid", nil
			end
			if not m.open() then
				return false, "the list didn't open", nil
			end
			if not m.select(label) then
				m.close()
				return false, `{label} couldn't be chosen`, nil
			end
			if not m.teleport() then
				return false, "couldn't start the teleport from the grid", nil
			end
			return true, nil, nil
		end,
	},
	{
		kind = "magic_mushtrees",
		module = "@volcren/mushtree",
		radius = 5,
		slack = 4,
		label = function(name: string): string?
			return string.match(name, "^%d+%.%s*(.+)$")
		end,
		gate = function(): (boolean, string?)
			local ok = lib("@volcren/journal").is_quest_complete("Bone Voyage")
			return ok, if ok then nil else "the mushtrees need Bone Voyage"
		end,
		go = pick_from_list,
	},
	{
		kind = "hot_air_balloons",
		module = "@volcren/balloon",
		radius = 7,
		slack = 6,
		label = numbered_name,
		consumable = true,
		items = function(m: any, label: string): string?
			local place = m.PLACES[label]
			if place == nil then
				return nil
			end
			return if Transports.BALLOON_STORAGE and m.has_log(label) then "" else `{place.log.id}=1`
		end,
		go = function(m: any, label: string): (boolean, string?, boolean?)
			local opened, why = m.open(nil, false)
			if not opened then
				return false, why or "the map didn't open", nil
			end
			local flown, not_flown = m.select(label)
			if not flown then
				m.close()
				return false, not_flown, true
			end
			return true, nil, nil
		end,
	},
	{
		kind = "gnome_gliders",
		module = "@volcren/gnomeglider",
		radius = 6,
		slack = 8,
		label = numbered_name,
		go = function(m: any, label: string): (boolean, string?, boolean?)
			local opened, why = m.open(nil, false)
			if not opened then
				return false, why or "the map didn't open", nil
			end
			if not m.select(label) then
				m.close()
				return false, `{label} isn't on the map`, nil
			end
			return true, nil, nil
		end,
	},
	{
		kind = "fairy_rings",
		module = "@volcren/fairyring",
		furniture = "fairy_ring",
		radius = 6,
		slack = 12,
		label = function(name: string): string?
			if string.match(name, "^%u %u %u$") ~= nil then
				return (string.gsub(name, " ", ""))
			end
			return if name == "ZANARIS" then "zanaris" else nil
		end,
		gate = function(): (boolean, string?)
			return lib("@volcren/fairyring").unlocked()
		end,
		items = function(m: any): string?
			return if m.needs_staff() then "DRAMEN_STAFF=1" else ""
		end,
		go = function(m: any, label: string, at: Loc?): (boolean, string?, boolean?)
			local ok, way = pcall(m.travel, label, nil, at)
			if not ok then
				return false, tostring(way), nil
			end
			return way ~= nil, if way == nil then "nothing happened" else nil, nil
		end,
	},
}

local HUB_BY_KIND: { [string]: Hub } = {}
for _, h in ipairs(HUBS) do
	HUB_BY_KIND[h.kind] = h
end

type HubStart = {
	rep: Host.TransportTile,
	menu: string,
	members: { Transport },
	option: string,
}
type HubEnd = { tile: Host.TransportTile, label: string, name: string, duration: number, row: Transport }
type HubData = { starts: { HubStart }, ends: { HubEnd } }

local hub_data: { [string]: HubData } = {}

local function load_hub(h: Hub): HubData
	local kept = hub_data[h.kind]
	if kept ~= nil then
		return kept
	end
	local house: { [number]: boolean } = {}
	for _, kind in { "teleportation_spells", "teleportation_items" } do
		for _, t in ipairs(rows_of(kind)) do
			local d = t.destination
			if d ~= nil and string.sub(t.name, 1, #HOUSE_SPELL) == HOUSE_SPELL then
				house[tile_key(d.x, d.y, d.plane)] = true
			end
		end
	end
	local function in_house(tile: Host.TransportTile): boolean
		return h.furniture == nil and house[tile_key(tile.x, tile.y, tile.plane)] == true
	end
	local rows: { Transport } = {}
	local ends: { HubEnd } = {}
	for _, t in ipairs(rows_of(h.kind)) do
		if t.origin ~= nil and t.destination == nil then
			if not in_house(t.origin) then
				table.insert(rows, t)
			end
		elseif t.origin == nil and t.destination ~= nil and not in_house(t.destination) then
			local label = h.label(t.name)
			if label ~= nil then
				table.insert(
					ends,
					{ tile = t.destination, label = label, name = t.name, duration = t.duration, row = t }
				)
			end
		end
	end
	local group: { number } = {}
	for i = 1, #rows do
		group[i] = i
	end
	local function root_of(i: number): number
		while group[i] ~= i do
			group[i] = group[group[i]]
			i = group[i]
		end
		return i
	end
	for i = 1, #rows do
		for j = i + 1, #rows do
			local a, b = rows[i].origin :: Host.TransportTile, rows[j].origin :: Host.TransportTile
			if rows[i].menu == rows[j].menu and within(a, b, 4) then
				group[root_of(j)] = root_of(i)
			end
		end
	end
	local members: { [number]: { Transport } } = {}
	for i = 1, #rows do
		local root = root_of(i)
		members[root] = members[root] or {}
		table.insert(members[root], rows[i])
	end
	local starts: { HubStart } = {}
	for root, list in pairs(members) do
		local row = rows[root]
		table.insert(starts, {
			rep = row.origin :: Host.TransportTile,
			menu = row.menu,
			members = list,
			option = string.match(row.menu, "^(%S+)") or "",
		})
	end
	local made = { starts = starts, ends = ends }
	hub_data[h.kind] = made
	return made
end

local function hub_id(kind: string, rep: Host.TransportTile, label: string): string
	return `{kind} {rep.x},{rep.y} {label}`
end

local placed_ids: { [HubStart]: { number } } = {}
local grown_now: { [HubStart]: { offers: boolean?, at: number } } = {}

local function offers_now(start: HubStart): boolean?
	local kept = grown_now[start]
	if kept ~= nil and time() - kept.at < Transports.VALID_FOR_MS then
		return kept.offers
	end
	local rep = start.rep
	local ids = placed_ids[start]
	if ids == nil then
		local placed = Host.cache_locs(
			{ x1 = rep.x - 5, y1 = rep.y - 5, x2 = rep.x + 5, y2 = rep.y + 5 },
			{ plane = rep.plane }
		)
		if placed ~= nil then
			local list: { number } = {}
			local seen: { [number]: boolean } = {}
			for _, loc in ipairs(placed) do
				if not seen[loc.id] then
					seen[loc.id] = true
					table.insert(list, loc.id)
				end
			end
			ids = list
			placed_ids[start] = list
		end
	end
	local views = if ids ~= nil then Host.loc_shown(ids) else nil
	local offers: boolean? = nil
	if views ~= nil then
		offers = false
		local wanted = string.lower(start.option)
		for _, view in ipairs(views) do
			if string.find(string.lower(view.name), "spirit tree", 1, true) ~= nil then
				for _, action in ipairs(view.actions) do
					if string.lower(action) == wanted then
						offers = true
					end
				end
			end
		end
	end
	if offers ~= true and (kept == nil or kept.offers ~= offers) then
		Log.log(
			"Transports",
			`no spirit tree to use at {rep.x}, {rep.y} now ({if offers == nil then "can't tell" else "not grown"})`
		)
	end
	grown_now[start] = { offers = offers, at = time() }
	return offers
end

type Node = { x: number, y: number, plane: number, folded_y: number, under: boolean, house: boolean }

type Legs = { [number]: { [number]: number | false } }

type Edge = {
	to: number,
	cost: number,
	route: Route?,
	hub: Hub?,
	start: HubStart?,
	finish: HubEnd?,
	items: string?,
	random: boolean?,
	ring_way: boolean?,
}

local gate_results: { [string]: { ok: boolean, at: number } } = {}
local function gate_open_now(hub: Hub): boolean
	if hub.gate == nil then
		return true
	end
	local kept = gate_results[hub.kind]
	if kept ~= nil and time() - kept.at < Transports.VALID_FOR_MS then
		return kept.ok
	end
	local ok, why = (hub.gate :: () -> (boolean, string?))()
	if not ok and (kept == nil or kept.ok) then
		Log.log("Transports", `{hub.kind} can't be used: {why or "no reason given"}`)
	end
	gate_results[hub.kind] = { ok = ok, at = time() }
	return ok
end

local function add_hub_edges(
	off: { [string]: boolean },
	opts: Options,
	c: Check,
	node: (p: Host.TransportTile) -> number,
	add: (from: number?, edge: Edge) -> ()
)
	local any_failed = next(failed) ~= nil
	local House = lib("@volcren/house")
	for _, hub in ipairs(HUBS) do
		if (opts.exclude and opts.exclude[hub.kind]) or off[hub.kind] then
			continue
		end
		local data = load_hub(hub)
		if #data.starts == 0 then
			continue
		end
		if not gate_open_now(hub) then
			continue
		end
		local starts: { HubStart } = {}
		local blocked: { HubStart } = {}
		local in_house = hub.furniture ~= nil and House.seen(hub.furniture) == true
		for _, start in ipairs(data.starts) do
			if House.is_tile(start.rep) then
				if not in_house then
					continue
				end
			elseif hub.object_start and offers_now(start) == false then
				table.insert(blocked, start)
				continue
			end
			for _, t in ipairs(start.members) do
				if row_ok(t, c) then
					table.insert(starts, start)
					break
				end
			end
		end
		if #starts == 0 then
			continue
		end
		local ends: { HubEnd } = {}
		local needs: { [HubEnd]: string } = {}
		for _, finish in ipairs(data.ends) do
			local need = if hub.items then hub.items(lib(hub.module), finish.label) else ""
			local usable = need ~= nil
				and items_ok({ items = need } :: any, c)
				and holds(finish.row, c)
				and Transports.skills_met(finish.row, c.levels)
				and Transports.quests_done(finish.row, c.quests)
				and (hub.end_usable == nil or hub.end_usable(lib(hub.module), finish.label))
				and (in_house or not House.is_tile(finish.tile))
			if usable then
				for _, start in ipairs(blocked) do
					if within(start.rep, finish.tile, 8) then
						usable = false
						break
					end
				end
			end
			if usable then
				table.insert(ends, finish)
				needs[finish] = need :: string
			end
		end
		local random = hub.random ~= nil and hub.random()
		local tries = if random then #data.ends else 1
		for _, start in ipairs(starts) do
			local from = node(start.rep)
			local slack = hub.slack + (if House.is_tile(start.rep) then Transports.HOUSE_SLACK_TICKS else 0)
			for _, finish in ipairs(ends) do
				local same_place = finish.tile.plane == start.rep.plane and gap(finish.tile, start.rep) < hub.radius
				if
					not same_place
					and wild_allowed(start.rep, finish.tile, c)
					and (not any_failed or not_failed(hub_id(hub.kind, start.rep, finish.label)))
				then
					add(from, {
						to = node(finish.tile),
						cost = (finish.duration + slack) * tries,
						hub = hub,
						start = start,
						finish = finish,
						items = needs[finish],
						random = random,
					})
				end
			end
		end
	end
end

local function replaced_by_house(edge: Edge): boolean
	local route = edge.route
	if route == nil then
		return true
	end
	return not Transports.NOT_REPLACED_BY_HOUSE[route.group] and route.kind ~= "house_exit"
end

local function prefer_house(nodes: { Node }, out: { [number]: { Edge } }, house: number?, inside: boolean)
	if house == nil then
		return
	end
	local reachable = inside
	for from, edges in pairs(out) do
		for _, edge in ipairs(edges) do
			reachable = reachable or (from ~= house and edge.to == house)
		end
	end
	if not reachable then
		return
	end
	local landings: { Node } = {}
	for _, edge in ipairs(out[house] or {}) do
		if edge.route == nil or edge.route.kind == "house" then
			table.insert(landings, nodes[edge.to])
		end
	end
	local function lands_near_house_trip(edge: Edge): boolean
		local at = nodes[edge.to]
		for _, landing in ipairs(landings) do
			if landing.plane == at.plane and gap(landing, at) <= Transports.PREFER_HOUSE_NEAR then
				return true
			end
		end
		return false
	end
	for from, edges in pairs(out) do
		if from ~= house then
			local kept: { Edge } = {}
			for _, edge in ipairs(edges) do
				if edge.ring_way or not (replaced_by_house(edge) and lands_near_house_trip(edge)) then
					table.insert(kept, edge)
				end
			end
			out[from] = kept
		end
	end
end

local function endpoints(from: Tile, goal: Tile)
	local a = { x = from.x, y = from.y, plane = from.plane or 0 }
	local b = { x = goal.x, y = goal.y, plane = goal.plane or from.plane or 0 }
	return a, b
end

local function foot_route(from: Tile, goal: Tile, opts: Options): boolean
	local a, b = endpoints(from, goal)
	local route = Host.world_route(a, b, gated(opts.shortcuts, opts.held).keys)
	return route == nil or route.reachable
end

type Climb = { over: Tile, onto: Tile }

local function climb_chain(from: Tile, goal: Tile, keys: { string }): ({ Climb }?, boolean)
	local chain: { Climb } = {}
	local a, b = endpoints(from, goal)
	for _ = 1, Transports.WALK_CLIMBS do
		local route = Host.world_route(a, b, keys)
		if route == nil or not route.known then
			return nil, #chain > 0
		end
		if not route.reachable then
			return nil, true
		end
		local over, onto = route.from, route.to
		if over == nil or onto == nil then
			return chain, true
		end
		table.insert(chain, { over = over, onto = onto })
		a = { x = onto.x, y = onto.y, plane = onto.plane }
	end
	return nil, true
end

local function climbing_walk_ticks(from: Tile, goal: Tile, opts: Options): number?
	local a, b = endpoints(from, goal)
	local chain, known = climb_chain(a, b, gated(opts.shortcuts, opts.held).keys)
	if chain == nil then
		return if known then math.huge else nil
	end
	local ticks = 0
	local at: Tile = a
	for _, climb in chain do
		ticks += gap(at, climb.over) * Transports.WALK_TICKS_PER_TILE + Transports.PLANE_CHANGE_TICKS
		at = climb.onto
	end
	return ticks + gap(at, b) * Transports.WALK_TICKS_PER_TILE
end

local function folded_gap(a: Tile, b: Tile): number
	local function fold(y: number): number
		return if y >= Transports.UNDERGROUND then y - Transports.UNDERGROUND else y
	end
	return math.max(math.abs(a.x - b.x), math.abs(fold(a.y) - fold(b.y)))
end

local function planner_reaches(from: Tile, goal: Tile, opts: Options): boolean
	if folded_gap(from, goal) > Transports.CONFIRM_WALK_TILES then
		return false
	end
	local a, b = endpoints(from, goal)
	local plan = Host.nav_plan(a, b, {
		near = Transports.CONFIRM_WALK_NEAR,
		allow_climbs = gated(opts.shortcuts, opts.held).keys,
		shortcut_saving = Transports.SHORTCUT_MIN_SAVING_TILES,
	})
	return plan ~= nil and plan.reached == true
end

local function planned_walk_ticks(from: Tile, goal: Tile, opts: Options): number?
	local far = folded_gap(from, goal)
	local range = Transports.PLANNED_WALK_TILES
	if far < range.min or far > range.max then
		return nil
	end
	local a, b = endpoints(from, goal)
	local plan = Host.nav_plan(a, b, {
		near = Transports.CONFIRM_WALK_NEAR,
		allow_climbs = gated(opts.shortcuts, opts.held).keys,
		shortcut_saving = Transports.SHORTCUT_MIN_SAVING_TILES,
	})
	if plan == nil or not plan.reached then
		return nil
	end
	return #plan.tiles * Transports.WALK_TICKS_PER_TILE + #plan.actions * Transports.PLANE_CHANGE_TICKS
end

function Transports.walkable(from: Tile, goal: Tile, options: Options?): boolean
	local opts: Options = options or {}
	return foot_route(from, goal, opts) or planner_reaches(from, goal, opts)
end

type Graph = {
	nodes: { Node },
	out: { [number]: { Edge } },
	walks: string?,
	known: { boolean },
	groups: { number },
	ring_way: boolean,
	split: { Graph }?,
}

local function build_graph(from: Tile, goals: { Tile }, opts: Options, inside: boolean): Graph
	local House = lib("@volcren/house")
	local plane = from.plane or 0
	local into_wild = if opts.wilderness ~= nil then opts.wilderness else Transports.WILDERNESS
	local check = new_check(from, into_wild)
	if opts.held ~= nil then
		check.held = opts.held
	end
	check.goal_in_ferox = #goals == 1 and Ferox.contains(goals[1].x, goals[1].y)
	local off = turned_off()

	local nodes: { Node } = {}
	local at: { [number]: number } = {}
	local function node(p: Host.TransportTile): number
		local key = tile_key(p.x, p.y, p.plane)
		local n = at[key]
		if n == nil then
			n = #nodes + 1
			nodes[n] = { x = p.x, y = p.y, plane = p.plane, folded_y = p.y, under = false, house = false }
			at[key] = n
		end
		return n
	end
	nodes[1] = { x = from.x, y = from.y, plane = plane, folded_y = from.y, under = false, house = false }
	at[tile_key(from.x, from.y, plane)] = 1
	for i, goal in ipairs(goals) do
		nodes[1 + i] = {
			x = goal.x,
			y = goal.y,
			plane = goal.plane or plane,
			folded_y = goal.y,
			under = false,
			house = false,
		}
	end

	local function lands_beside(t: Transport): boolean
		local d = t.destination :: Host.TransportTile
		return t.origin == nil and d.plane == plane and gap(d, from) < Transports.LAND_DISTANCE
	end

	local out: { [number]: { Edge } } = { [1] = {} }
	local function add(from_node: number?, edge: Edge)
		local list = out[from_node or 1]
		if list == nil then
			list = {}
			out[from_node or 1] = list
		end
		table.insert(list, edge)
	end
	local way = fairy_ring_way()
	local ring_way = false
	for _, family in ipairs(FAMILIES) do
		for _, route in ipairs(routes_of(family)) do
			local excluded = opts.exclude and (opts.exclude[route.group] or opts.exclude[route.name])
			if
				not excluded
				and not off[route.setting or route.group]
				and not_failed(route.id)
				and family.usable(route, check)
			then
				local t = route.transport
				local leads = leads_to_ring(way, t)
				ring_way = ring_way or leads
				if lands_beside(t) then
					continue
				end
				add(if t.origin ~= nil then node(t.origin) else nil, {
					to = node(t.destination :: Host.TransportTile),
					cost = t.duration + route.slack,
					route = route,
					ring_way = leads,
				})
			end
		end
	end
	add_hub_edges(off, opts, check, node, add)
	if opts.prefer_house then
		prefer_house(nodes, out, at[tile_key(House.TILE.x, House.TILE.y, House.TILE.plane)], inside)
	end

	for _, n in ipairs(nodes) do
		n.under = n.y >= Transports.UNDERGROUND
		n.folded_y = if n.under then n.y - Transports.UNDERGROUND else n.y
		n.house = n.x == House.TILE.x and n.y == House.TILE.y
	end
	local reach = Host.world_reach(nodes :: any, gated(opts.shortcuts, opts.held).keys)
	return {
		nodes = nodes,
		out = out,
		walks = if reach then reach.walks else nil,
		known = if reach then reach.known else table.create(#nodes, false),
		groups = if reach then reach.groups else table.create(#nodes, 0),
		ring_way = ring_way,
	}
end

local function straight_ticks(a: Node, b: Node): number
	local ticks = math.max(math.abs(a.x - b.x), math.abs(a.folded_y - b.folded_y)) * Transports.WALK_TICKS_PER_TILE
	return if a.under ~= b.under or a.plane ~= b.plane then ticks + Transports.PLANE_CHANGE_TICKS else ticks
end

local function walks(bits: string?, bit: number): boolean
	return bits == nil or bit32.btest(string.byte(bits, bit // 8 + 1), bit32.lshift(1, bit % 8))
end

local function walk_ticks(g: Graph, u: number, v: number): number
	local a, b = g.nodes[u], g.nodes[v]
	if a.house ~= b.house or not walks(g.walks, (u - 1) * #g.nodes + v - 1) then
		return math.huge
	end
	return straight_ticks(a, b)
end

type Search = { dist: { number }, back: { number }, via: { Edge | false }, count: number }

type Step = { from: number, to: number, edge: Edge | false }

local function shortest(g: Graph, legs: Legs, goals: number): Search
	local nodes = g.nodes
	local count = #nodes
	local xs: { number } = table.create(count, 0)
	local ys: { number } = table.create(count, 0)
	local levels: { number } = table.create(count, 0)
	local houses: { boolean } = table.create(count, false)
	local bits, groups = g.walks, g.groups
	for i, n in ipairs(nodes) do
		xs[i], ys[i], houses[i] = n.x, n.folded_y, n.house
		levels[i] = n.plane + (if n.under then 4 else 0)
	end
	local per_tile = Transports.WALK_TICKS_PER_TILE
	local climb = Transports.PLANE_CHANGE_TICKS
	local states = count * 2
	local dist: { number } = table.create(states, math.huge)
	local back: { number } = table.create(states, 0)
	local via: { Edge | false } = table.create(states, false)
	local done: { boolean } = table.create(states, false)
	local heap_cost: { number } = { 0 }
	local heap_state: { number } = { 1 }
	local function push(cost: number, state: number)
		local i = #heap_cost + 1
		while i > 1 do
			local parent = i // 2
			if heap_cost[parent] <= cost then
				break
			end
			heap_cost[i], heap_state[i] = heap_cost[parent], heap_state[parent]
			i = parent
		end
		heap_cost[i], heap_state[i] = cost, state
	end
	local function pop(): (number, number)
		local cost, state = heap_cost[1], heap_state[1]
		local n = #heap_cost
		local last_cost, last_state = heap_cost[n], heap_state[n]
		heap_cost[n], heap_state[n] = nil, nil
		n -= 1
		if n > 0 then
			local i = 1
			while true do
				local child = i * 2
				if child > n then
					break
				end
				if child < n and heap_cost[child + 1] < heap_cost[child] then
					child += 1
				end
				if heap_cost[child] >= last_cost then
					break
				end
				heap_cost[i], heap_state[i] = heap_cost[child], heap_state[child]
				i = child
			end
			heap_cost[i], heap_state[i] = last_cost, last_state
		end
		return cost, state
	end
	dist[1] = 0
	local unsettled = goals
	while #heap_cost > 0 do
		local best, s = pop()
		if done[s] or best > dist[s] then
			continue
		end
		done[s] = true
		local u = if s > count then s - count else s
		if u >= 2 and u <= 1 + goals and not (done[u] and done[count + u]) then
			unsettled -= 1
			if unsettled == 0 then
				break
			end
		end
		if s == u then
			local ux, uy, level, house = xs[u], ys[u], levels[u], houses[u]
			local row, group = (u - 1) * count - 1, groups[u]
			local known = legs[u]
			for v = 1, count do
				local w = count + v
				if v == u or done[w] or houses[v] ~= house then
					continue
				end
				local planned = if known ~= nil then known[v] else nil
				local cost
				if planned then
					cost = best + planned
				elseif groups[v] == group or walks(bits, row + v) then
					local dx, dy = math.abs(ux - xs[v]), math.abs(uy - ys[v])
					cost = best + (if dx > dy then dx else dy) * per_tile + (if levels[v] ~= level then climb else 0)
				else
					continue
				end
				if cost < dist[w] then
					dist[w], back[w], via[w] = cost, s, false
					push(cost, w)
				end
			end
		end
		for _, edge in ipairs(g.out[u] or {}) do
			local cost = best + edge.cost
			if cost < dist[edge.to] then
				dist[edge.to], back[edge.to], via[edge.to] = cost, s, edge
				push(cost, edge.to)
			end
		end
	end
	return { dist = dist, back = back, via = via, count = count }
end

local function cost_to(search: Search, n: number): number
	return math.min(search.dist[n], search.dist[search.count + n])
end

local function path_to(search: Search, n: number): { Step }
	local count = search.count
	local function node(state: number): number
		return if state > count then state - count else state
	end
	local at = if search.dist[count + n] < search.dist[n] then count + n else n
	local steps: { Step } = {}
	while at ~= 1 do
		local before = search.back[at]
		table.insert(steps, 1, { from = node(before), to = node(at), edge = search.via[at] })
		at = before
	end
	return steps
end

local function is_ring(edge: Edge): boolean
	return edge.hub ~= nil and edge.hub.kind == "fairy_rings"
end

local function is_other_teleport(edge: Edge): boolean
	return edge.route ~= nil and edge.route.transport.origin == nil and not edge.ring_way
end

local function strays(path: { Step }): boolean
	local first = if path[1] ~= nil then path[1].edge else false
	if not first or not is_other_teleport(first) then
		return false
	end
	for _, step in ipairs(path) do
		if step.edge and is_ring(step.edge) then
			return true
		end
	end
	return false
end

local function without(g: Graph, dropped: (Edge) -> boolean): Graph
	local out: { [number]: { Edge } } = {}
	for from, edges in pairs(g.out) do
		local kept: { Edge } = {}
		for _, edge in ipairs(edges) do
			if not dropped(edge) then
				table.insert(kept, edge)
			end
		end
		out[from] = kept
	end
	local made = table.clone(g)
	made.out = out
	return made
end

local function searches(g: Graph, legs: Legs, goals: number): { Search }
	local all = shortest(g, legs, goals)
	local strayed = false
	if g.ring_way then
		for n = 2, 1 + goals do
			strayed = strayed or (cost_to(all, n) ~= math.huge and strays(path_to(all, n)))
		end
	end
	if not strayed then
		return { all }
	end
	local split = g.split or { without(g, is_ring), without(g, is_other_teleport) }
	g.split = split
	return { shortest(split[1], legs, goals), shortest(split[2], legs, goals) }
end

local function cheapest(g: Graph, legs: Legs): Search
	local found = searches(g, legs, 1)
	local other = found[2]
	return if other ~= nil and cost_to(other, 2) < cost_to(found[1], 2) then other else found[1]
end

local function remember_leg(legs: Legs, u: number, v: number, ticks: number | false)
	local row = legs[u]
	if row == nil then
		row = {}
		legs[u] = row
	end
	row[v] = ticks
end

local function plan_leg(g: Graph, legs: Legs, u: number, v: number, opts: Options): boolean
	local row = legs[u]
	if row ~= nil and row[v] ~= nil then
		return false
	end
	local ticks: number? = nil
	if walk_ticks(g, u, v) ~= math.huge then
		local a, b = g.nodes[u], g.nodes[v]
		ticks = planned_walk_ticks(a, b, opts) or climbing_walk_ticks(a, b, opts)
	end
	remember_leg(legs, u, v, ticks or false)
	return true
end

local function plan_path(g: Graph, legs: Legs, path: { Step }, opts: Options): boolean
	local fresh = false
	for _, step in ipairs(path) do
		if not step.edge and plan_leg(g, legs, step.from, step.to, opts) then
			fresh = true
		end
	end
	return fresh
end

local function nearest_path(g: Graph, found: { Search }, goals: number): { Step }?
	local best: { Step }? = nil
	local best_cost = math.huge
	for n = 2, 1 + goals do
		if g.known[n] then
			for _, search in ipairs(found) do
				local cost = cost_to(search, n)
				if cost < best_cost then
					best, best_cost = path_to(search, n), cost
				end
			end
		end
	end
	return best
end

function Transports.costs(from: Tile, goals: { Tile }, options: Options?): { number }
	local House = lib("@volcren/house")
	local inside = House.inside()
	if inside then
		House.survey()
		from = House.TILE
	end
	local opts: Options = options or {}
	local g = build_graph(from, goals, opts, inside)
	local legs: Legs = {}
	local found: { Search } = searches(g, legs, #goals)
	for _ = 1, Transports.PLANNED_WALK_SEARCHES do
		local path = nearest_path(g, found, #goals)
		if path == nil or not plan_path(g, legs, path, opts) then
			break
		end
		found = searches(g, legs, #goals)
	end
	local costs: { number } = {}
	for i = 1, #goals do
		costs[i] = math.huge
		for _, search in ipairs(found) do
			if g.known[1 + i] then
				costs[i] = math.min(costs[i], cost_to(search, 1 + i))
			end
		end
	end
	return costs
end

function Transports.choose(from: Tile, goal: Tile, options: Options?): Choice?
	local opts: Options = options or {}
	local House = lib("@volcren/house")
	local inside = House.inside()
	if inside then
		House.survey()
		if gap(from, goal) <= House.SIZE then
			return nil
		end
		from = House.TILE
	end
	local plane = goal.plane or from.plane or 0
	local g = build_graph(from, { { x = goal.x, y = goal.y, plane = plane } }, opts, inside)
	local legs: Legs = {}
	local function walked(u: number, v: number): number
		local row = legs[u]
		local ticks = if row ~= nil then row[v] else nil
		return if ticks then ticks else walk_ticks(g, u, v)
	end

	local base = walk_ticks(g, 1, 2)
	local planned = if not inside and base ~= math.huge then planned_walk_ticks(from, goal, opts) else nil
	local climbing = if not inside
			and base ~= math.huge
			and planned == nil
		then climbing_walk_ticks(from, goal, opts)
		else nil
	local direct = planned or climbing or base
	remember_leg(legs, 1, 2, if planned ~= nil or climbing ~= nil then direct else false)

	local best: { Step }? = nil
	local ticks = math.huge
	local function keep(path: { Step })
		local total = 0
		for _, step in ipairs(path) do
			local edge = step.edge
			if edge then
				total += edge.cost
			else
				plan_leg(g, legs, step.from, step.to, opts)
				total += walked(step.from, step.to)
			end
		end
		if total < ticks then
			best, ticks = path, total
		end
	end
	local search = cheapest(g, legs)
	for _ = 1, Transports.PLANNED_WALK_SEARCHES do
		if cost_to(search, 2) == math.huge then
			break
		end
		local path = path_to(search, 2)
		local fresh = plan_path(g, legs, path, opts)
		keep(path)
		if not fresh then
			break
		end
		search = cheapest(g, legs)
	end
	if cost_to(search, 2) ~= math.huge then
		keep(path_to(search, 2))
	end

	if best == nil or ticks == math.huge then
		return nil
	end
	local first: Edge? = nil
	local rides_carpet = false
	for _, step in ipairs(best) do
		local edge = step.edge
		if edge then
			first = first or edge
			if edge.route ~= nil and edge.route.transport.kind == "magic_carpets" then
				rides_carpet = true
			end
		end
	end
	if first == nil then
		return nil
	end
	local needed = opts.min_saving_ticks or (if rides_carpet then 0 else Transports.MIN_SAVING_TICKS)
	if direct ~= math.huge and direct - ticks < needed then
		return nil
	end
	if direct == math.huge and planner_reaches(from, goal, opts) then
		return nil
	end
	local saved = if direct == math.huge then 1e9 else direct - ticks
	local route = first.route
	if route ~= nil then
		return {
			kind = route.kind,
			transport = route.transport,
			id = route.id,
			spell = route.spell,
			option = route.option,
			ticks = ticks,
			saved = saved,
		}
	end
	local start, finish, hub = first.start :: HubStart, first.finish :: HubEnd, first.hub :: Hub
	local trip = {
		kind = hub.kind,
		origin = start.rep,
		destination = finish.tile,
		name = finish.name,
		label = finish.label,
		menu = start.menu,
		duration = finish.duration,
		items = first.items or "",
		consumable = hub.consumable == true,
		random = first.random == true,
	}
	return {
		kind = hub.kind,
		transport = trip :: any,
		id = hub_id(hub.kind, start.rep, finish.label),
		spell = "",
		option = nil,
		ticks = ticks,
		saved = saved,
	}
end

local function owed(choice: Choice): { { { ItemToken } } }
	local t = choice.transport
	local lists: { { { ItemToken } } } = {}
	if choice.kind == "item_on" then
		local item = string.match(t.menu, "^Use (.-) %-> ") or ""
		table.insert(lists, { { { text = item, ids = ids_of(item), quantity = 1 } } })
	end
	local items = t.items or ""
	local note = if (t.note or "") ~= "" then read_note(t.note :: string) else nil
	local passed = note ~= nil and note_passed(note)
	if choice.kind == "canoe" then
		return if no_canoe_axe ~= nil then { parse_items("AXE=1") } else {}
	end
	if choice.kind == "link" then
		if note == nil then
			table.insert(lists, parse_items(items))
		elseif not passed then
			table.insert(lists, parse_items(note.items))
		end
		return lists
	end
	if t.kind == "magic_carpets" and lib("@volcren/diaries").tier("desert", "hard") == true then
		return lists
	end
	if items ~= "" and not (passed and note ~= nil and note.items == items) then
		table.insert(lists, parse_items(items))
	end
	if note ~= nil and not passed and not some_row_names(note) then
		table.insert(lists, parse_items(note.items))
	end
	return lists
end

local charges_of: { [number]: number } = {}

local function charges(id: number): number
	local kept = charges_of[id]
	if kept ~= nil then
		return kept
	end
	local name = lib("@volcren/item").name(id)
	if name == nil then
		return 0
	end
	local count = tonumber(string.match(name, "%((%d+)%)%s*$")) or 0
	charges_of[id] = count
	return count
end

local function charge_rank(id: number): number
	local count = charges(id)
	return if count == 0 then math.huge else count
end

local function fewest_charges(takes: { [number]: number }): number
	local fewest = math.huge
	for id in takes do
		fewest = math.min(fewest, charge_rank(id))
	end
	return fewest
end

local function settle_tokens(
	alternatives: { { ItemToken } },
	have: { [number]: number },
	bank: { [number]: number },
	worn: { [number]: boolean }
): ({ ItemToken }?, { [number]: number })
	local best: { ItemToken }? = nil
	local best_takes: { [number]: number } = {}
	local best_charges = math.huge
	for _, from_bank in { false, true } do
		for _, tokens in ipairs(alternatives) do
			local takes: { [number]: number } = {}
			local all = true
			for _, token in ipairs(tokens) do
				local ids = token.ids
				if ids == nil then
					all = unlocked(token) == true
				elseif not wears(token, worn) then
					local short = token.quantity - count_of(have, ids)
					for _, id in ipairs(if from_bank then ids else {}) do
						local n = math.min(short, (bank[id] or 0) - (takes[id] or 0))
						if n > 0 then
							takes[id] = (takes[id] or 0) + n
							short -= n
						end
					end
					all = short <= 0
				end
				if not all then
					break
				end
			end
			if all and not from_bank then
				return tokens, takes
			end
			if all and (best == nil or fewest_charges(takes) < best_charges) then
				best, best_takes, best_charges = tokens, takes, fewest_charges(takes)
			end
		end
	end
	return best, best_takes
end

local function use_up(tokens: { ItemToken }, have: { [number]: number }, worn: { [number]: boolean })
	for _, token in ipairs(tokens) do
		local left = token.quantity
		for _, id in ipairs(if wears(token, worn) then {} else token.ids or {}) do
			if charges(id) > 1 then
				continue
			end
			local n = math.min(left, have[id] or 0)
			have[id] = (have[id] or 0) - n
			left -= n
		end
	end
end

local function walk_climbs(from: Tile, to: Tile, ways: Gated): { Transport }
	local found: { Transport } = {}
	for _, climb in climb_chain(from, to, ways.keys) or {} do
		local over, onto = climb.over, climb.onto
		local rows = ways.by_ends[`{over.x},{over.y},{over.plane}>{onto.x},{onto.y},{onto.plane}`]
		if rows ~= nil then
			table.insert(found, rows[1])
		end
	end
	return found
end

function Transports.withdrawals(from: Tile, goal: Tile | { Tile }, options: Options?): ({ Withdrawal }?, string?)
	if not lib("@volcren/bankmain").is_open() then
		return nil, "the bank isn't open"
	end
	local slots: { Host.ItemSlot }? = Host.item_container(lib("@volcren/bankmain").CONTAINER)
	if slots == nil then
		return nil, "the bank can't be read"
	end
	local bank: { [number]: number } = {}
	for _, item in ipairs(slots) do
		if item.id > 0 and item.quantity > 0 then
			bank[item.id] = (bank[item.id] or 0) + item.quantity
		end
	end
	local have, pouch_read = held_counts()
	if not pouch_read then
		return nil, "the rune pouch can't be read"
	end
	local taken: { Withdrawal } = {}
	if not Transports.ENABLED then
		return taken, nil
	end
	local worn = worn_now()
	local Walker = lib("@volcren/walker")
	local opts: Options = table.clone(options or {} :: Options)
	if opts.prefer_house == nil then
		opts.prefer_house = Walker.PREFER_HOUSE
	end
	local slot_of: { [number]: number } = {}
	local function take(alternatives: { { ItemToken } }): { ItemToken }?
		local tokens, takes = settle_tokens(alternatives, have, bank, worn)
		for id, n in takes do
			have[id] = (have[id] or 0) + n
			bank[id] -= n
			local slot = slot_of[id]
			if slot == nil then
				table.insert(taken, { id = id, quantity = n })
				slot_of[id] = #taken
			else
				taken[slot].quantity += n
			end
		end
		return tokens
	end
	local stops: { Tile } = if (goal :: any).x ~= nil then { goal :: Tile } else goal :: { Tile }
	local at: Tile = from
	for _, stop in ipairs(stops) do
		for _ = 1, Walker.TRANSPORT_HOPS do
			local pool = table.clone(have)
			for id, n in bank do
				pool[id] = (pool[id] or 0) + n
			end
			opts.held = pool
			local choice = Transports.choose(at, stop, opts)
			local walk_to = if choice == nil then stop else choice.transport.origin
			if walk_to ~= nil then
				for _, climb in walk_climbs(at, walk_to :: Tile, gated(opts.shortcuts, pool)) do
					take(parse_items(climb.items))
				end
			end
			if choice == nil then
				break
			end
			for _, alternatives in owed(choice) do
				local tokens = take(alternatives)
				if tokens ~= nil and (choice.kind == "spell" or choice.transport.consumable) then
					use_up(tokens, have, worn)
				end
			end
			local to = choice.transport.destination
			if to == nil then
				break
			end
			at = to
		end
		at = stop
	end
	return taken, nil
end

function Transports.settle()
	Widgets.wait_within(function(): boolean
		return Host.game_state().game_state == GameState.LOGGED_IN
	end, Transports.SETTLE_TIMEOUT_MS, 200)
end

local stepping: ((Tile) -> boolean)? = nil

local function walk_near(tile: Host.TransportTile, near: number): boolean
	local here = lib("@volcren/player").position()
	if within(here, tile, near) then
		return true
	end
	return lib("@volcren/walker").walk(
		tile,
		{ near = near, transports = false, plane = tile.plane, on_step = stepping }
	)
end

local function wait_to_land(
	name: string,
	to: Host.TransportTile,
	timeout_ms: number,
	before: Tile?
): (boolean, boolean?)
	if is_house(to) then
		local House = lib("@volcren/house")
		if
			not Widgets.wait_for(function(): boolean
				return House.inside() or BankpinKeypad.is_open()
			end, timeout_ms, 100)
		then
			return false, nil
		end
		if not House.inside() then
			local entered = BankpinKeypad.enter()
			if entered ~= "entered" and entered ~= "closed" then
				BankpinKeypad.close()
				Log.log("Transports", `{name}: the house PIN wasn't entered ({entered})`)
				return false, entered ~= "failed"
			end
			if not Widgets.wait_for(House.inside, timeout_ms, 100) then
				return false, nil
			end
		end
		Transports.settle()
		return true, nil
	end
	local Player = lib("@volcren/player")
	local last = before or Player.position()
	local deadline = time() + timeout_ms
	while time() < deadline do
		local now = Player.position()
		if now ~= nil then
			last = last or now
			local arrived = within(now, to, Transports.ARRIVED_NEAR)
			if arrived or now.plane ~= last.plane or gap(now, last) >= Transports.LAND_DISTANCE then
				if gap(now, to) > 10 then
					Log.log("Transports", `{name} landed at {now.x}, {now.y}, not near {to.x}, {to.y}`)
				end
				Transports.settle()
				return true, nil
			end
			last = now
		end
		sleep(100)
	end
	return false, nil
end

local function wait_to_leave_house(timeout_ms: number): boolean
	local House = lib("@volcren/house")
	local left = Widgets.wait_for(function(): boolean
		return lib("@volcren/player").position() ~= nil and not House.inside()
	end, timeout_ms, 100)
	if left then
		Transports.settle()
	end
	return left
end

local function wait_near(to: Host.TransportTile, near: number, timeout_ms: number): boolean
	local Player = lib("@volcren/player")
	return Widgets.wait_within(function(): boolean
		return within(Player.position(), to, near)
	end, timeout_ms, 150)
end

local function wait_for_cast(t: Transport): (boolean, boolean?)
	local Player = lib("@volcren/player")
	local timeout = Transports.LAND_TIMEOUT_MS
	local takes = (t.duration or 0) * 600 + Transports.SLOW_CAST_SLACK_MS
	if takes > timeout then
		timeout = takes
		local deadline = time() + Transports.SLOW_CAST_START_MS
		while not Player.is_animating() do
			if time() >= deadline then
				fail(t.name, "the cast didn't start")
				return false, true
			end
			sleep(50)
		end
	end
	local landed, final = wait_to_land(t.name, t.destination :: Host.TransportTile, timeout)
	if landed then
		return true, nil
	end
	return fail(t.name, "didn't work"), final
end

function Transports.cast(choice: Choice): (boolean, boolean?)
	local Magic = lib("@volcren/magic")
	local t = choice.transport
	log_saving(`casting {t.name}`, choice)
	local ok = (Magic.is_open() or Magic.open()) and Magic.interact(choice.spell, choice.option or "Cast")
	if not ok then
		return fail(t.name, "didn't work"), nil
	end
	return wait_for_cast(t)
end

function Transports.minigame(choice: Choice): (boolean, boolean?)
	local t = choice.transport
	log_saving(t.name, choice)
	local ok, why = lib("@volcren/minigames").teleport(choice.spell, choice.option)
	if not ok then
		return fail(t.name, why or "couldn't start it"), nil
	end
	return wait_for_cast(t)
end

function Transports.disembark(to: Tile): boolean
	local Player = lib("@volcren/player")
	local Objects = lib("@volcren/objects")
	local plane = to.plane or 0
	local function arrived(): boolean
		local now = Player.position()
		return now ~= nil and now.plane == plane and gap(now, to) <= Transports.ARRIVED_NEAR
	end
	local crossing = time() + Transports.CROSS_TIMEOUT_MS
	while not arrived() and time() < crossing do
		local now = Player.position()
		local plank = if now then Objects.nearest(Transports.GANGPLANK, { x = now.x, y = now.y }) else nil
		if plank ~= nil and Objects.interact(plank, "Cross") then
			Widgets.wait_for(arrived, 5000, 150)
		else
			sleep(300)
		end
	end
	if not arrived() then
		return false
	end
	Transports.settle()
	return true
end

local function use_pool()
	local drank, why = lib("@volcren/house").refresh()
	if drank then
		Log.log("Transports", "drank from the house pool")
	elseif why ~= nil then
		Log.log("Transports", why)
	end
end

function Transports.hub(choice: Choice): (boolean, boolean?)
	local t = choice.transport :: any
	local hub = HUB_BY_KIND[choice.kind]
	local from, to = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
	local label = t.label :: string
	local id = choice.id or hub_id(choice.kind, from, label)
	log_saving(`{choice.kind} to {label}`, choice)
	local at: Loc? = nil
	if is_house(from) then
		local House = lib("@volcren/house")
		if not House.inside() then
			return fail(id, "not in the house"), nil
		end
		use_pool()
		at = House.reach(House.FURNITURE[hub.furniture :: string])
		if at == nil then
			fail(id, "can't get to it in this house")
			return false, true
		end
	elseif not walk_near(from, Transports.DOCK_NEAR) then
		return fail(id, "couldn't walk to the start"), nil
	end
	local before = if t.random then lib("@volcren/player").position() else nil
	local ok, went, why, final = pcall(hub.go, lib(hub.module), label, at, t.random)
	if not ok then
		return fail(id, tostring(went)), nil
	end
	if not went then
		fail(id, why or "didn't work")
		return false, final
	end
	local landed = if is_house(from) and not is_house(to)
		then wait_to_leave_house(Transports.HUB_TIMEOUT_MS)
		else wait_to_land(
			id,
			to,
			if t.random then Transports.RANDOM_TIMEOUT_MS else Transports.HUB_TIMEOUT_MS,
			before
		)
	if not landed then
		return fail(id, "the trip didn't happen"), nil
	end
	return true, nil
end

local AFFIRMATIVE = { "yes", "ok", "okay", "sure", "pay", "go", "travel", "take", "accept", "board" }

function Transports.dialogue_pick(options: { { text: string } }, hints: { string }): string?
	for _, option in ipairs(options) do
		local text = string.lower(option.text)
		for _, hint in ipairs(hints) do
			if #hint >= 4 and string.find(text, hint, 1, true) ~= nil then
				return option.text
			end
		end
	end
	for _, option in ipairs(options) do
		local text = string.lower(option.text)
		for _, word in ipairs(AFFIRMATIVE) do
			if string.sub(text, 1, #word) == word then
				return option.text
			end
		end
	end
	return nil
end

local function buy_ticket(fare: string, stop: string?): boolean
	local Player = lib("@volcren/player")
	local Npcs = lib("@volcren/npcs")
	local ChatOptions = lib("@volcren/chat_options")
	local me = Player.position()
	if me == nil then
		return false
	end
	local conductor: Host.Npc? = nil
	local npcs: { Host.Npc } = Npcs.find() or {}
	for _, npc in ipairs(npcs) do
		if string.find(string.lower(npc.name or ""), "conductor", 1, true) ~= nil then
			if conductor == nil or Npcs.distance(npc, me) < Npcs.distance(conductor, me) then
				conductor = npc
			end
		end
	end
	if conductor == nil or Npcs.distance(conductor, me) > Transports.RIDE_NPC_RANGE then
		Log.log("Transports", "the cart wants a ticket and no conductor is near")
		return false
	end
	if not Npcs.interact(conductor, "Talk-to") then
		Log.log("Transports", "couldn't talk to the conductor")
		return false
	end
	local deadline = time() + Transports.TICKET_TIMEOUT_MS
	local bought_at: number? = nil
	local idle_since = time()
	while time() < deadline do
		local choices: { { text: string } }? = ChatOptions.get()
		if choices ~= nil and #choices > 0 then
			idle_since = time()
			local pick: string? = nil
			for _, option in ipairs(choices) do
				local text = string.lower(option.text)
				if pick == nil and string.find(text, "ticket", 1, true) ~= nil then
					pick = option.text
				elseif pick == nil and stop ~= nil and string.find(text, string.lower(stop), 1, true) ~= nil then
					pick = option.text
				elseif pick == nil and fare ~= "" and string.find(text, fare, 1, true) ~= nil then
					pick = option.text
				elseif pick == nil and string.sub(text, 1, 3) == "buy" then
					pick = option.text
					bought_at = time()
				end
			end
			if pick == nil then
				Log.log(
					"Transports",
					`the conductor offers {ChatOptions.to_string(choices) or "?"}: no ticket among them`
				)
				return false
			end
			ChatOptions.select(pick)
		elseif ChatOptions.contains_continue() then
			idle_since = time()
			ChatOptions.continue_chat()
		elseif bought_at ~= nil and time() - bought_at > Transports.TICKET_DONE_MS then
			return true
		elseif time() - idle_since > Transports.TICKET_IDLE_MS then
			return bought_at ~= nil
		end
		sleep(Transports.RIDE_POLL_MS)
	end
	return bought_at ~= nil
end

function Transports.ride(choice: Choice): (boolean, boolean?)
	local t = choice.transport
	local from, to = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
	local id = choice.id or ends_id("ride", t)
	local words: { string } = {}
	for word in string.gmatch(t.menu, "%S+") do
		table.insert(words, word)
	end
	local target = tonumber(words[#words])
	if target == nil or #words < 2 then
		return fail(id, "can't read the menu in the data"), nil
	end
	table.remove(words)
	local options: { string } = {}
	for n = #words - 1, 1, -1 do
		table.insert(options, table.concat(words, " ", 1, n))
	end
	local hints: { string } = {}
	if t.name ~= "" then
		table.insert(hints, string.lower(numbered_name(t.name) or t.name))
	end
	for _, option in ipairs(options) do
		table.insert(hints, string.lower(option))
	end
	local Player = lib("@volcren/player")
	local Npcs = lib("@volcren/npcs")
	local Objects = lib("@volcren/objects")
	local ChatOptions = lib("@volcren/chat_options")
	local before = Player.position()
	if before == nil then
		return false, nil
	end
	log_saving(`boarding {t.menu}`, choice)
	local by_destination = gap(before, to) <= Transports.ABOARD_NEAR and gap(before, from) > Transports.ABOARD_NEAR
	if by_destination then
		if before.plane ~= to.plane and not Transports.disembark(to) then
			return fail(id, "couldn't get off the boat"), nil
		end
		return true, nil
	end
	if not walk_near(from, Transports.DOCK_NEAR) then
		return fail(id, "couldn't walk to the boarding tile"), nil
	end
	local npc = Npcs.nearest(target, from)
	local loc = if npc == nil then Objects.nearest(target, from) else nil
	if npc == nil and loc == nil then
		for n = #words - 1, 1, -1 do
			local named = Objects.nearest(table.concat(words, " ", n + 1), from)
			if named ~= nil and gap(named, from) <= Transports.RIDE_NPC_RANGE then
				loc, options = named, { table.concat(words, " ", 1, n) }
				break
			end
		end
	end
	local picked = false
	if npc == nil and loc == nil then
		local Minimenu = lib("@volcren/minimenu")
		local Camera = lib("@volcren/camera")
		local near: { { npc: Host.Npc, gap: number } } = {}
		local npcs: { Host.Npc } = Npcs.find() or {}
		for _, candidate in ipairs(npcs) do
			local gap = gap(candidate, from)
			if gap <= Transports.RIDE_NPC_RANGE then
				table.insert(near, { npc = candidate, gap = gap })
			end
		end
		table.sort(near, function(a: { npc: Host.Npc, gap: number }, b: { npc: Host.Npc, gap: number }): boolean
			local a_named = string.find(t.menu, a.npc.name, 1, true) ~= nil
			local b_named = string.find(t.menu, b.npc.name, 1, true) ~= nil
			if a_named ~= b_named then
				return a_named
			end
			return a.gap < b.gap
		end)
		for i = 1, math.min(#near, Transports.RIDE_NPC_LOOKS) do
			local candidate = near[i].npc
			for _ = 1, 2 do
				if picked then
					break
				end
				Camera.face({ x = candidate.x, y = candidate.y }, true)
				if Npcs.click(candidate, "right") then
					sleep(250)
					local offered: string? = nil
					local entries: { Host.MenuEntry } = Minimenu.entries() or {}
					for _, entry in ipairs(entries) do
						for _, option in ipairs(options) do
							if offered == nil and string.lower(entry.option) == string.lower(option) then
								offered = entry.option
							end
						end
					end
					if offered ~= nil and Minimenu.select(offered) then
						npc, picked = candidate, true
					else
						Minimenu.close()
					end
				end
			end
			if picked then
				break
			end
		end
	end
	if npc == nil and loc == nil then
		return fail(id, `nothing with id {target} or offering {table.concat(options, " / ")} is near`), nil
	end
	local start = Player.position() or before
	local clicked = picked
	local function click_target(): boolean
		for _, option in ipairs(options) do
			local done = if npc ~= nil then Npcs.interact(npc, option) else Objects.approach(loc, option)
			if done then
				return true
			end
		end
		return false
	end
	local Chat = lib("@volcren/chat")
	local seen = (Chat.last_message() or { uid = 0 }).uid
	if not clicked then
		clicked = click_target()
	end
	if not clicked then
		return fail(id, `none of the options {table.concat(options, " / ")} could be clicked`), nil
	end
	local ticket_tried = false
	local deadline = time() + Transports.RIDE_TIMEOUT_MS
	local underground = start.y >= 6400
	local last_said: string? = nil
	local quiet_since = time()
	local clicked_at = time()
	local answered = false
	while time() < deadline do
		local now = Player.position()
		if now ~= nil then
			local moved = gap(now, start)
			local near_destination = gap(now, to) <= Transports.ARRIVED_NEAR + 10
			if
				moved >= Transports.RIDE_LAND_DISTANCE
				or (near_destination and moved >= Transports.LAND_DISTANCE)
				or (now.y >= 6400) ~= underground
			then
				if is_house(to) then
					if not wait_to_land(id, to, Transports.RIDE_VOYAGE_MS) then
						return fail(id, "the house didn't load"), nil
					end
					return true, nil
				end
				local voyage = time() + Transports.RIDE_VOYAGE_MS
				while time() < voyage and gap(now, to) > Transports.ARRIVED_NEAR + 10 do
					sleep(Transports.RIDE_POLL_MS)
					now = Player.position() or now
				end
				Transports.settle()
				if t.kind == "magic_carpets" then
					Widgets.wait_within(function(): boolean
						return Player.pose() ~= Transports.CARPET_POSE
					end, Transports.RIDE_VOYAGE_MS, Transports.RIDE_POLL_MS)
					Player.wait_server_still(Transports.RIDE_VOYAGE_MS)
				end
				now = Player.position() or now
				if now.plane ~= to.plane then
					Random.sleep(Transports.RIDE_DOCK_PAUSE_MS[1], Transports.RIDE_DOCK_PAUSE_MS[2])
				end
				if now.plane ~= to.plane and not Transports.disembark(to) then
					local after = Player.position() :: Tile
					local plank = Objects.nearest(Transports.GANGPLANK, after)
					fail(
						id,
						`couldn't get off the boat: landed at {now.x}, {now.y} on plane {now.plane}, now at {after.x}, {after.y} plane {after.plane}; gangplank {if plank
							then `{plank.id} at {plank.x}, {plank.y} plane {plank.plane}`
							else "none loaded"}`
					)
					return false, nil
				end
				now = Player.position() or now
				if gap(now, to) > Transports.ARRIVED_NEAR + 10 then
					Log.log("Transports", `{id}: landed at {now.x}, {now.y}, not near {to.x}, {to.y}`)
				end
				return true, nil
			end
		end
		local messages: { { uid: number, kind: number, text: string } } = Chat.new_messages(seen) or {}
		for _, message in ipairs(messages) do
			seen = math.max(seen, message.uid)
			if
				not ticket_tried
				and message.kind ~= Chat.MessageType.DIALOG
				and string.find(string.lower(message.text), "ticket", 1, true) ~= nil
			then
				ticket_tried = true
				local fare = string.match(t.items, "COINS=(%d+)") or ""
				Log.log("Transports", `{id}: the cart wants a ticket ({fare} coins)`)
				if not buy_ticket(fare, Transports.TICKET_STOPS[`{to.x},{to.y}`]) then
					return fail(id, "couldn't buy the ticket"), nil
				end
				seen = (Chat.last_message() or { uid = seen }).uid
				if not click_target() then
					return fail(id, "couldn't click the cart again after buying the ticket"), nil
				end
				clicked_at, quiet_since, last_said = time(), time(), nil
			end
		end
		local speech = ChatOptions.speech()
		if speech ~= nil then
			last_said = `{speech.name}: {speech.text}`
		end
		local choices = ChatOptions.get()
		local can_continue = ChatOptions.contains_continue()
		if (choices ~= nil and #choices > 0) or can_continue then
			quiet_since = time()
			answered = true
		end
		local silent_ms = if t.kind == "magic_carpets" then Transports.CARPET_SILENT_MS else Transports.RIDE_SILENT_MS
		if last_said == nil and not answered and time() - clicked_at > silent_ms then
			return fail(id, "nothing was said and nothing happened"), nil
		end
		if last_said ~= nil and time() - quiet_since > Transports.RIDE_QUIET_MS then
			Log.log("Transports", `{id}: the conversation ended and nothing happened; last said "{last_said}"`)
			return false, true
		end
		if choices ~= nil and #choices > 0 then
			local pick = Transports.dialogue_pick(choices, hints)
			if pick == nil then
				Log.log("Transports", `{id}: no option to pick among {ChatOptions.to_string(choices) or "?"}`)
				return false, nil
			end
			if not ChatOptions.select(pick) and ChatOptions.find(pick) ~= nil then
				ChatOptions.select(pick, nil, 0)
			end
		elseif can_continue then
			ChatOptions.continue_chat()
		end
		sleep(Transports.RIDE_POLL_MS)
	end
	return fail(id, "the trip didn't happen"), nil
end

function Transports.sail(choice: Choice): boolean
	local t = choice.transport
	local dock, to = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
	local label = string.match(t.name, "^%w+:%s*(.+)$")
	local id = choice.id or t.name
	if label == nil then
		return fail(id, "no destination name in the data")
	end
	local option = string.match(t.menu, "^(%S+)")
	if option == nil then
		return fail(id, "the data doesn't say what to say to the trader")
	end
	local before = lib("@volcren/player").position()
	if before == nil then
		return false
	end
	log_saving(`sailing to {label}`, choice)
	if gap(before, to) > Transports.ABOARD_NEAR then
		if not walk_near(dock, Transports.DOCK_NEAR) then
			return fail(id, "couldn't walk to the dock")
		end
		local opened, why = Chartering.open(option, dock)
		if not opened then
			return fail(id, why or "the destination list didn't open")
		end
		if Chartering.select(label :: any) == nil then
			return fail(id, `{label} isn't in the list`)
		end
		if not wait_to_land(id, to, Transports.CHARTER_SAIL_TIMEOUT_MS) then
			return fail(id, "the boat didn't come")
		end
	end
	if not Transports.disembark(to) then
		return fail(id, "couldn't get off the boat")
	end
	return true
end

function Transports.pass(choice: Choice): boolean
	local t = choice.transport
	local o, d = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
	local id = choice.id or ends_id("link", t)
	local option, target = string.match(t.menu, "^(%S+)%s+(.-)%s+%d+%s*$")
	if option == nil or target == nil then
		return fail(id, "the data doesn't say what to click")
	end
	Log.log("Transports", `going through the {target} at {o.x}, {o.y}`)
	if not walk_near(o, Transports.LINK_ARRIVED_NEAR) then
		return fail(id, "couldn't walk to it")
	end
	local Objects = lib("@volcren/objects")
	local gate = Objects.nearest(target, { x = (o.x + d.x) // 2, y = (o.y + d.y) // 2 })
	if gate == nil then
		return fail(id, `no {target} in sight`)
	end
	if not Objects.interact(gate, { "Pass", option }) then
		return fail(id, "couldn't click it")
	end
	if not wait_near(d, Transports.LINK_ARRIVED_NEAR, Transports.LINK_TIMEOUT_MS) then
		return fail(id, "didn't get through")
	end
	return true
end

function Transports.use_on(choice: Choice): boolean
	local t = choice.transport
	local o, d = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
	local id = choice.id or ends_id("item_on", t)
	local item, target, loc_id = string.match(t.menu, "^Use (.-) %-> (.-)%s+(%d+)%s*$")
	if item == nil or target == nil then
		return fail(id, "the data doesn't say what to use on what")
	end
	local ids = ids_of(item)
	if ids == nil then
		return fail(id, `can't tell what a {item} is`)
	end
	if not walk_near(o, Transports.LINK_ARRIVED_NEAR) then
		return fail(id, "couldn't walk to it")
	end
	local Inventory = lib("@volcren/inventory")
	local Objects = lib("@volcren/objects")
	local loc = Objects.nearest(tonumber(loc_id) :: number, o) or Objects.nearest(target, o)
	if loc == nil then
		return fail(id, `no {target} in sight`)
	end
	if not Inventory.select(ids) then
		return fail(id, `couldn't pick up the {item}`)
	end
	if not Objects.interact(loc, "Use") then
		Inventory.deselect()
		return fail(id, "couldn't click it")
	end
	if not wait_near(d, Transports.LINK_ARRIVED_NEAR, Transports.LINK_TIMEOUT_MS) then
		return fail(id, "didn't get across")
	end
	return true
end

function Transports.pull(choice: Choice): boolean
	local t = choice.transport
	local o, d = t.origin :: Host.TransportTile, t.destination :: Host.TransportTile
	local id = choice.id or ends_id("lever", t)
	local option, target, object = string.match(t.menu, "^(%S+)%s+(.-)%s+(%d+)%s*$")
	if option == nil or target == nil or object == nil then
		return fail(id, "the data doesn't say what to click")
	end
	Log.log("Transports", `pulling the {target} at {o.x}, {o.y}`)
	if not walk_near(o, 1) then
		return fail(id, "couldn't walk to it")
	end
	local Objects = lib("@volcren/objects")
	local lever = Objects.nearest(tonumber(object) :: number, o) or Objects.nearest(target, o)
	if lever == nil then
		return fail(id, `no {target} in sight`)
	end
	if Objects.distance(lever, o) > Transports.LEVER_OBJECT_NEAR then
		return fail(id, `no {target} close enough to {o.x}, {o.y}`)
	end
	if not Objects.interact(lever, { option }) then
		return fail(id, "couldn't click it")
	end
	if not wait_near(d, Transports.LEVER_ARRIVED_NEAR, Transports.LEVER_TIMEOUT_MS) then
		return fail(id, "didn't get across")
	end
	Transports.settle(d)
	return true
end

local function plain(text: string): string
	local t = string.lower((string.gsub(text, "<[^>]*>", "")))
	t = string.gsub(t, "['`]", "")
	t = string.gsub(t, "\u{2019}", "")
	t = string.gsub(t, "^%s*%d+[%.:]%s*", "")
	t = string.gsub(t, "[%.%s]+$", "")
	return t
end

local function best_line(lines: { string }, label: string): string?
	local want = plain(label)
	for _, line in ipairs(lines) do
		if plain(line) == want then
			return line
		end
	end
	for _, line in ipairs(lines) do
		if want ~= "" and string.find(plain(line), want, 1, true) ~= nil then
			return line
		end
	end
	return nil
end

local function place_line(lines: { string }, place: string): string?
	local other = Transports.OTHER_OPTIONS[place]
	return best_line(lines, place) or (if other ~= nil then best_line(lines, other) else nil)
end

local function label_parts(label: string): { string }
	local parts: { string } = {}
	for part in string.gmatch(label .. ": ", "(.-): ") do
		table.insert(parts, part)
	end
	return parts
end

local function in_list(list: { string }, option: string): boolean
	for _, x in ipairs(list) do
		if string.lower(x) == string.lower(option) then
			return true
		end
	end
	return false
end

local function find_held(ids: { number }): (any?, number?)
	local wanted: { [number]: boolean } = {}
	for _, id in ipairs(ids) do
		wanted[id] = true
	end
	local modules = {
		{ Transports.INVENTORY, "@volcren/inventory" },
		{ Transports.WORN, "@volcren/wornitems" },
	}
	local module: string?, slot: number?, fewest = nil, nil, math.huge
	for _, m in ipairs(modules) do
		for _, item in ipairs(Host.item_container(m[1] :: number) or {}) do
			if wanted[item.id] and (module == nil or charge_rank(item.id) < fewest) then
				module, slot, fewest = m[2] :: string, item.slot, charge_rank(item.id)
			end
		end
	end
	return if module ~= nil then lib(module) else nil, slot
end

local function item_options(module: any, slot: number): { string }
	local Minimenu = lib("@volcren/minimenu")
	local held = module.item(slot)
	local name = if held then string.lower(Host.item_name(held.id) or "") else ""
	module.hover_slot(slot)
	local waited = 0
	while waited <= 800 do
		local entries: { Host.MenuEntry }? = Minimenu.entries()
		local about = entries ~= nil
			and entries[1] ~= nil
			and (name == "" or string.find(string.lower(entries[1].target), name, 1, true) ~= nil)
		if entries ~= nil and #entries > 1 and about then
			local options: { string } = {}
			for _, e in ipairs(entries) do
				table.insert(options, e.option)
			end
			return options
		end
		sleep(50)
		waited += 50
	end
	return {}
end

local function direct_option(options: { string }, label: string?): string?
	local direct: { string } = {}
	for _, option in ipairs(options) do
		if not in_list(Transports.ITEM_NOT_TELEPORT, option) and not in_list(Transports.ITEM_OPENERS, option) then
			table.insert(direct, option)
		end
	end
	if label ~= nil then
		local parts = label_parts(label)
		return place_line(direct, parts[#parts])
	end
	for _, option in ipairs(options) do
		if in_list(Transports.ITEM_OPENERS, option) then
			return option
		end
	end
	return direct[1]
end

local function pinned_option(options: { string }, name: string): string?
	local pinned = string.match(Transports.split(name), " %(([^()]+)%)$")
	if pinned == nil then
		return nil
	end
	for _, option in ipairs(options) do
		if plain(option) == plain(pinned) and not in_list(Transports.ITEM_NOT_TELEPORT, option) then
			return option
		end
	end
	return nil
end

local function close_dialogue(): boolean
	local ChatOptions = lib("@volcren/chat_options")
	local Chatbox = lib("@volcren/chatbox")
	local Keyboard = lib("@volcren/keyboard")
	local function closed(): boolean
		local lines = ChatOptions.get()
		return (lines == nil or #lines == 0) and not Chatbox.is_open(Chatbox.MESSAGEBOX)
	end
	for _ = 1, 3 do
		if closed() then
			return true
		end
		Keyboard.key_press(Keyboard.keys.ESCAPE)
		sleep(600)
	end
	return closed()
end

local function refused_unlock(t: Transport): string?
	local Chatbox = lib("@volcren/chatbox")
	for key, text in pairs(Transports.UNLOCK_REFUSALS) do
		if string.find(t.items, key, 1, true) ~= nil and string.find(Chatbox.text() or "", text, 1, true) ~= nil then
			return key
		end
	end
	return nil
end

local function find_in_submenus(module: any, slot: number, label: string): (string?, string?)
	local Minimenu = lib("@volcren/minimenu")
	module.hover_slot(slot)
	if not Minimenu.open() then
		return nil, nil
	end
	local parts = label_parts(label)
	local parents: { string } = {}
	local entries: { Host.MenuEntry } = Minimenu.entries() or {}
	for _, e in ipairs(entries) do
		if e.submenu then
			table.insert(parents, e.option)
		end
	end
	for _, parent in ipairs(parents) do
		if Minimenu.open_submenu(parent) then
			local lines: { string } = {}
			local submenu: { Host.MenuEntry } = Minimenu.submenu_entries(parent) or {}
			for _, e in ipairs(submenu) do
				table.insert(lines, e.option)
			end
			local line = place_line(lines, parts[#parts])
			if line ~= nil then
				return parent, line
			end
		end
	end
	Minimenu.close()
	return nil, nil
end

local function row_item_ids(t: Transport): { number }
	local ids: { number } = {}
	for id in string.gmatch(t.items, "(%d+)=%d+") do
		table.insert(ids, tonumber(id) :: number)
	end
	return ids
end

function Transports.use_item(choice: Choice): (boolean, boolean?)
	local Player = lib("@volcren/player")
	local ChatOptions = lib("@volcren/chat_options")
	local Interact = lib("@volcren/interact")
	local Mounted = lib("@volcren/mounted")
	local Ates = lib("@volcren/ates")
	local Toplevel = lib("@volcren/toplevel")
	local t = choice.transport
	local to = t.destination :: Host.TransportTile
	local label = choice.option
	local module, slot = find_held(row_item_ids(t))
	local before = Player.position()
	if module == nil or slot == nil or before == nil then
		Log.log("Transports", `{t.name}: the item isn't held`)
		return false, true
	end
	close_dialogue()
	local clicked = false
	local dialogue_parent: string? = nil
	local clicked_at = 0
	local Minimenu = lib("@volcren/minimenu")
	local options = item_options(module, slot)
	if #options == 0 then
		local top = (Minimenu.entries() or {})[1]
		local shown = if top then Minimenu.text(top) else "nothing"
		Log.log("Transports", `{t.name}: couldn't read the menu of slot {slot}, it showed "{shown}"`)
		return false, nil
	end
	local direct = pinned_option(options, t.name) or direct_option(options, label)
	if direct ~= nil then
		Log.log("Transports", `{t.name}: "{direct}", saves about {math.floor(choice.saved)} ticks`)
		clicked = module.interact_slot(slot, direct)
	else
		local parent, line = nil, nil
		if label ~= nil then
			parent, line = find_in_submenus(module, slot, label)
		end
		if parent ~= nil and line ~= nil then
			if prefers_quick() then
				Log.log("Transports", `{t.name}: "{parent}" > "{line}", saves about {math.floor(choice.saved)} ticks`)
				local before_click = Minimenu.clicked()
				clicked = Minimenu.select_submenu(line, nil, parent)
					and (before_click == nil or Minimenu.wait_click(before_click) ~= nil)
			else
				Log.log(
					"Transports",
					`{t.name}: "{parent}" and the dialogue, saves about {math.floor(choice.saved)} ticks`
				)
				local _, ok = Interact.open_menu({ parent }, nil, false)
				clicked = ok == true
				dialogue_parent = parent
			end
			if not clicked then
				Minimenu.close()
			end
		else
			local opener: string? = nil
			for _, name in ipairs(Transports.ITEM_OPENERS) do
				for _, option in ipairs(options) do
					if opener == nil and string.lower(option) == string.lower(name) then
						opener = option
					end
				end
			end
			if opener == nil then
				Log.log("Transports", `{t.name}: no option of the item gives it`)
				return false, true
			end
			Log.log("Transports", `{t.name}: "{opener}" and the dialogue`)
			clicked = module.interact_slot(slot, opener)
		end
	end
	if not clicked then
		return false, nil
	end
	clicked_at = time()
	local last = Player.position() or before
	local seen_dialogue = false
	local parts = if label ~= nil then label_parts(label) else {}
	local step = 1
	local seen = ""
	local deadline = time() + Transports.ITEM_TIMEOUT_MS
	while time() < deadline do
		local now = Player.position()
		if is_house(to) and BankpinKeypad.is_open() then
			return wait_to_land(t.name, to, Transports.ITEM_TIMEOUT_MS)
		end
		if now ~= nil then
			if now.plane ~= last.plane or gap(now, last) >= Transports.LAND_DISTANCE then
				if is_house(to) then
					return wait_to_land(t.name, to, Transports.ITEM_TIMEOUT_MS)
				end
				if gap(now, to) > 10 then
					Log.log("Transports", `{t.name} landed at {now.x}, {now.y}, not near {to.x}, {to.y}`)
				end
				Transports.settle()
				return true, nil
			end
			last = now
		end
		local refused = refused_unlock(t)
		if refused ~= nil then
			refused_unlocks[refused] = true
			Log.log("Transports", `{t.name}: refused, {refused} isn't unlocked, left out for this run`)
			close_dialogue()
			return false, true
		end
		local listed = if Mounted.is_open() then Mounted elseif Ates.is_open() then Ates else nil
		if label ~= nil and listed ~= nil then
			seen_dialogue = true
			local names: { string } = {}
			local destinations: { { name: string } } = listed.destinations() or {}
			for _, d in ipairs(destinations) do
				table.insert(names, d.name)
			end
			local name = best_line(names, parts[#parts])
			if name == nil then
				Log.log("Transports", `{t.name}: the list ({table.concat(names, ", ")}) has no "{label}"`)
				Toplevel.escape_clear()
				return false, true
			end
			if not listed.select(name) then
				Toplevel.escape_clear()
				return false, nil
			end
		end
		local lines: { { text: string } }? = ChatOptions.get()
		local shown = ChatOptions.to_string(lines) or ""
		if lines ~= nil and #lines > 0 then
			seen_dialogue = true
		elseif dialogue_parent ~= nil and not seen_dialogue and time() - clicked_at > Transports.ITEM_DIALOGUE_MS then
			dialogue_parent = nil
			local parent, line = find_in_submenus(module, slot, label :: string)
			if parent ~= nil and line ~= nil then
				Log.log("Transports", `{t.name}: no dialogue, "{parent}" > "{line}" instead`)
				Minimenu.select_submenu(line, nil, parent)
			end
		end
		if lines ~= nil and #lines > 0 and shown ~= seen then
			seen = shown
			local texts: { string } = {}
			for _, line in ipairs(lines) do
				table.insert(texts, line.text)
			end
			local text: string? = nil
			for i = step, #parts do
				text = best_line(texts, parts[i])
				if text ~= nil then
					step = i + 1
					break
				end
			end
			local picked = text ~= nil and ChatOptions.select(text)
			if text ~= nil and not picked and ChatOptions.find(text) ~= nil then
				picked = ChatOptions.select(text, nil, 0)
			end
			if picked then
				seen = ""
			elseif text ~= nil then
				Log.log("Transports", `{t.name}: couldn't pick "{text}" in the dialogue`)
				close_dialogue()
				return false, nil
			else
				Log.log("Transports", `{t.name}: the dialogue ({shown}) has no "{label or "?"}"`)
				close_dialogue()
				return false, true
			end
		end
		sleep(100)
	end
	Log.log("Transports", `{t.name} didn't work`)
	return false, nil
end

function Transports.teleport_item(name: string): (boolean, boolean?)
	local row: Transport? = nil
	for _, t in ipairs(rows_of("teleportation_items")) do
		if t.name == name then
			row = row or t
			if find_held(row_item_ids(t)) ~= nil then
				row = t
				break
			end
		end
	end
	if row == nil then
		Log.log("Transports", `no teleport item called {name} in the data`)
		return false, true
	end
	local item, destination = Transports.split(row.name)
	return Transports.use_item({
		kind = "item",
		transport = row,
		id = row.name,
		spell = item,
		option = destination,
		ticks = row.duration,
		saved = 0,
	})
end

function Transports.teleport_spell(name: string): (boolean, boolean?)
	for _, t in ipairs(rows_of("teleportation_spells")) do
		if t.name == name then
			local spell, option = spell_and_option(t)
			return Transports.cast({
				kind = "spell",
				transport = t,
				id = t.name,
				spell = spell,
				option = option,
				ticks = t.duration,
				saved = 0,
			})
		end
	end
	Log.log("Transports", `no teleport spell called {name} in the data`)
	return false, true
end

function Transports.failed_lately(choice: Choice): boolean
	return not not_failed(choice.id or choice.transport.name)
end

function Transports.whistle(choice: Choice): (boolean, boolean?)
	local Quetzal = lib("@volcren/quetzal")
	local t = choice.transport
	local label = choice.option :: string
	local to = t.destination :: Host.TransportTile
	log_saving(t.name, choice)
	if Quetzal.recharge_due() then
		local recharged, why = Quetzal.recharge()
		if recharged then
			return true, nil
		end
		Log.log("Transports", `{t.name}: no recharge ({why or "unknown"}), flying on what's left`)
		local at_goal = label == Quetzal.Site.HunterGuild and Quetzal.at_guild()
		if at_goal or within(lib("@volcren/player").position(), to, Transports.ARRIVED_NEAR) then
			return true, nil
		end
	end
	if Quetzal.is_last(label) and prefers_quick() then
		if not Quetzal.signal_last() then
			return false, nil
		end
		if wait_to_land(t.name, to, Transports.ITEM_TIMEOUT_MS) then
			return true, nil
		end
		Log.log("Transports", `{t.name}: nothing happened (no charges?)`)
		return false, true
	end
	local opened, why = Quetzal.signal()
	if not opened then
		Log.log("Transports", `{t.name}: {why or "the map didn't open"}`)
		return false, true
	end
	if not Quetzal.select(label) then
		Quetzal.close()
		return false, nil
	end
	return wait_to_land(t.name, to, Transports.ITEM_TIMEOUT_MS), nil
end

function Transports.wear_for_climb(from: Host.NavTile, to: Host.NavTile, option: string): boolean
	local t: Transport? = nil
	for _, row in ipairs(gated().by_ends[`{from.x},{from.y},{from.plane}>{to.x},{to.y},{to.plane}`] or {}) do
		if string.sub(row.menu, 1, #option + 1) == `{option} ` then
			t = row
		end
	end
	if t == nil then
		return true
	end
	for _, group in ipairs(Transports.WORN_GROUPS) do
		if string.find(t.items, group, 1, true) ~= nil then
			local wanted: { [number]: boolean } = {}
			for _, id in ipairs(ids_of(group) or {}) do
				wanted[id] = true
			end
			local function find(container: number): number?
				for _, item in ipairs(Host.item_container(container) or {}) do
					if wanted[item.id] then
						return item.slot
					end
				end
				return nil
			end
			if find(Transports.WORN) == nil then
				local slot = find(Transports.INVENTORY)
				if slot == nil then
					return fail(group, "not held")
				end
				if not lib("@volcren/wornitems").wear_slot(slot) then
					return fail(group, "couldn't put it on")
				end
			end
		end
	end
	return true
end

function Transports.buy_for_climb(from: Host.NavTile, to: Host.NavTile, option: string): boolean
	local t: Transport? = nil
	for _, row in ipairs(gated().by_ends[`{from.x},{from.y},{from.plane}>{to.x},{to.y},{to.plane}`] or {}) do
		if string.sub(row.menu, 1, #option + 1) == `{option} ` then
			t = row
		end
	end
	if t == nil or not needs_pass(t) then
		return true
	end
	local c = new_check()
	if desert_elite() or holds_pass(held(c)) then
		return true
	end
	if not can_buy_pass(t, c) then
		return fail(Transports.PASS_ITEM, `needs {Transports.PASS_COINS} coins and a free slot`)
	end
	local o = t.origin :: Host.TransportTile
	local range = Transports.PASS_GATES[pass_gate(t) :: number]
	local Npcs = lib("@volcren/npcs")
	local seller: Host.Npc? = nil
	local npcs: { Host.Npc } = Npcs.find() or {}
	for _, npc in ipairs(npcs) do
		local near = Npcs.distance(npc, o)
		if
			near <= range
			and (seller == nil or near < Npcs.distance(seller, o))
			and table.find(Npcs.options(npc.id) or {}, Transports.PASS_OPTION) ~= nil
		then
			seller = npc
		end
	end
	if seller == nil then
		return fail(Transports.PASS_ITEM, `no one near the {o.x}, {o.y} gate offers {Transports.PASS_OPTION}`)
	end
	Log.log("Transports", `buying a pass from {seller.name}`)
	if not Npcs.interact(seller, Transports.PASS_OPTION) then
		return fail(Transports.PASS_ITEM, `couldn't {Transports.PASS_OPTION} from {seller.name}`)
	end
	local deadline = time() + Transports.PASS_TIMEOUT_MS
	while not holds_pass((held_counts())) do
		if time() >= deadline then
			return fail(Transports.PASS_ITEM, "didn't get one")
		end
		sleep(50)
	end
	return true
end

local function holds_falcon(): boolean
	for _, item in ipairs(Host.item_container(Transports.WORN) or {}) do
		if Transports.FALCON_GLOVES[item.id] then
			return true
		end
	end
	return false
end

function Transports.return_falcon(): boolean
	if not holds_falcon() then
		return true
	end
	local Npcs = lib("@volcren/npcs")
	local me = lib("@volcren/player").position()
	local falconer: Host.Npc? = if me then Npcs.nearest(Transports.FALCONER, me) else nil
	if falconer == nil then
		return fail("falcon", `{Transports.FALCONER} isn't near to take it back`)
	end
	Log.log("Transports", `returning the falcon to {Transports.FALCONER}`)
	if not Npcs.interact(falconer, Transports.FALCON_OPTION) then
		return fail("falcon", `couldn't {Transports.FALCON_OPTION} on {Transports.FALCONER}`)
	end
	local deadline = time() + Transports.FALCON_TIMEOUT_MS
	while holds_falcon() do
		if time() >= deadline then
			return fail("falcon", "wasn't taken back")
		end
		sleep(50)
	end
	return true
end

function Transports.house(choice: Choice): (boolean, boolean?)
	local House = lib("@volcren/house")
	local t = choice.transport
	local furniture, label = choice.spell, choice.option :: string
	local id = choice.id or ends_id("house", t)
	if not House.inside() then
		return fail(id, "not in the house"), nil
	end
	use_pool()
	log_saving(`house {furniture} to {label}`, choice)
	local started, why, pointless = House.start_teleport(furniture, label)
	if started then
		return wait_to_leave_house(Transports.HUB_TIMEOUT_MS), nil
	end
	if pointless then
		house_missing[id] = true
		fail(id, why or "it isn't there")
		return false, true
	end
	return fail(id, why or "couldn't use it"), nil
end

function Transports.house_exit(choice: Choice): boolean
	use_pool()
	Log.log("Transports", "leaving the house")
	if not lib("@volcren/house").leave() then
		return fail(choice.id or "house exit", "couldn't leave")
	end
	Transports.settle()
	return true
end

function Transports.canoe(choice: Choice): (boolean, boolean?)
	local Canoe = lib("@volcren/canoe")
	local t = choice.transport
	local from = t.origin :: Host.TransportTile
	log_saving(`canoe to {t.name}`, choice)
	if not walk_near(from, Transports.DOCK_NEAR) then
		return false, nil
	end
	local level = if t.skills[1] ~= nil then t.skills[1].level else nil
	local ok, why = Canoe.travel(t.name, Canoe.kind_for_level(level))
	if ok then
		Transports.settle()
		return true, nil
	end
	Log.log("Transports", `canoe to {t.name}: {why or "failed"}`)
	if why == Canoe.NO_AXE then
		no_canoe_axe = axes_held((held_counts()))
		return false, true
	end
	return false, why == Canoe.CANT_REACH
end

function Transports.scroll_book(choice: Choice): (boolean, boolean?)
	local Scrollbook = lib("@volcren/scrollbook")
	local t = choice.transport
	log_saving(t.name, choice)
	local opened, why = Scrollbook.open()
	if not opened then
		Log.log("Transports", `{t.name}: {why or "the book didn't open"}`)
		return false, true
	end
	if not Scrollbook.select(choice.option) then
		Scrollbook.close()
		return false, nil
	end
	return wait_to_land(t.name, t.destination :: Host.TransportTile, Transports.ITEM_TIMEOUT_MS), nil
end

local function runner(name: string): (Choice) -> (boolean, boolean?)
	return function(choice: Choice): (boolean, boolean?)
		return (Transports :: any)[name](choice)
	end
end

Transports.runners = {
	minigame = runner("minigame"),
	scroll_book = runner("scroll_book"),
	quetzal_whistle = runner("whistle"),
	spell = runner("cast"),
	item = runner("use_item"),
	charter = runner("sail"),
	link = runner("pass"),
	lever = runner("pull"),
	ride = runner("ride"),
	house = runner("house"),
	house_exit = runner("house_exit"),
	item_on = runner("use_on"),
	canoe = runner("canoe"),
} :: { [string]: (Choice) -> (boolean, boolean?) }
for _, hub in ipairs(HUBS) do
	Transports.runners[hub.kind] = runner("hub")
end

local function already_there(choice: Choice): boolean
	local to = choice.transport.destination
	if to == nil then
		return false
	end
	local now = lib("@volcren/player").position()
	return within(now, to, Transports.ARRIVED_NEAR)
end

function Transports.use(choice: Choice): boolean
	local run = Transports.runners[choice.kind]
	if run == nil then
		return false
	end
	local id = choice.id or choice.transport.name
	for attempt = 1, Transports.ATTEMPTS do
		local ok, final = run(choice)
		if ok then
			return true
		end
		if final then
			failed[id] = time()
			Log.log("Transports", `{id}: refused, left out for a while`)
			return false
		end
		Log.log("Transports", `{id}: attempt {attempt} of {Transports.ATTEMPTS} failed`)
		if attempt < Transports.ATTEMPTS then
			sleep(Transports.RETRY_PAUSE_MS)
			if already_there(choice) then
				return true
			end
		end
	end
	failed[id] = time()
	Log.log("Transports", `{id}: failed {Transports.ATTEMPTS} times, left out for a while`)
	return false
end

function Transports.travel(from: Tile, goal: Tile, options: Options?): (boolean, boolean, boolean)
	if not Transports.ENABLED then
		return false, false, false
	end
	local choice = Transports.choose(from, goal, options)
	if choice == nil then
		return false, false, false
	end
	stepping = options and options.on_step
	local ok, used = pcall(Transports.use, choice)
	stepping = nil
	if not ok then
		error(used, 0)
	end
	local random = (choice.transport :: any).random == true
	return used, not used, random
end

return Transports
