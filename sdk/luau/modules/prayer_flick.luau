--!strict
local Geometry = require("@volcren/geometry")
local Host = require("@volcren/host")
local Log = require("@volcren/log")
local Mouse = require("@volcren/mouse")
local Player = require("@volcren/player")
local Players = require("@volcren/players")
local Prayer = require("@volcren/prayer")
local Random = require("@volcren/random")
local Ticks = require("@volcren/ticks")
local Widgets = require("@volcren/widgets")
local Wornitems = require("@volcren/wornitems")
local time = Host.time
local Box = Geometry.Box
type Point = Geometry.Point
type PlayerInfo = Host.PlayerInfo

export type Mode = "one_tick" | "lazy"
export type Options = {
	mode: (Mode | (() -> Mode))?,
	attack: boolean?,
	defence: boolean?,
	rest: boolean?,
	hold: ((tick: number) -> boolean)?,
	late: (() -> boolean)?,
	interrupt: (() -> boolean)?,
}
export type TabOptions = {
	defence: ((tick: number) -> Prayer.PrayerRef?)?,
	attack: (Prayer.PrayerRef | { Prayer.PrayerRef })?,
	late: ((on: boolean) -> boolean)?,
	interrupt: (() -> boolean)?,
}
export type Range = { mode: number, min: number, max: number }

local PrayerFlick = {}

PrayerFlick.BURST_TICKS = { mode = 120, min = 60, max = 250 } :: Range
PrayerFlick.REST_TICKS = { mode = 30, min = 12, max = 60 } :: Range
PrayerFlick.PAUSE_TICKS = { mode = 50, min = 30, max = 100 } :: Range
PrayerFlick.MAX_MISSES = 3
PrayerFlick.OFFSETS_MS = { 0, 300, 150 }
PrayerFlick.CHECK_MS = 150
PrayerFlick.TAB_LAST_MS = 400
PrayerFlick.LANDS_MS = 700
PrayerFlick.LOOK_AHEAD_TICKS = 4
PrayerFlick.PROTECTION = { "protect_from_magic", "protect_from_missiles", "protect_from_melee" }

local TAG = "PrayerFlick"
local POLL_MS = 20
local PLAN_MS = { from = 40, to = 250 }
local NEXT_TICK_MS = Ticks.MS * 0.75
local DELAY_MS = { 0, 110 }
local PRESS_MS = { 45, 90 }
local GAP_MS = { 45, 110 }
local SETTLE_MS = 1500
local MISS_DECAY = 0.1
local GAP_TICKS = { min = 2, max = 8 }
local SURE_VOTES = 3
local SURE_GAPS = 2
local COMBAT_SKILLS = {
	Attack = true,
	Strength = true,
	Defence = true,
	Ranged = true,
	Magic = true,
	Hitpoints = true,
} :: { [string]: boolean }
local ME = -1

type Start = { index: number, id: number, animation: number }
type Seen = { mine: number?, hurt: boolean, gained: boolean, npcs: { Start } }
type Fight = { me: PlayerInfo?, attackers: { Host.Npc } }

local swings: { [string]: { [number]: boolean } } = {}
local votes: { [string]: number } = {}
local gaps: { [string]: { [number]: number } } = {}
local lasts: { [number]: number } = {}

local S = {
	weapon = "",
	tick = nil :: number?,
	tick_at = nil :: number?,
	seen = {} :: { [number]: Seen },
	animations = {} :: { [number]: number },
	splats = nil :: { [number]: number }?,
	xp = nil :: number?,
	fight = { me = nil, attackers = {} } :: Fight,
	on = true,
	misses = 0,
	paused = 0,
	offset = 1,
	tried = 1,
	settling = false,
	burst = nil :: number?,
	resting = 0,
}

local function roll(range: Range): number
	return math.floor(Random.mode(range.mode, range.min, range.max))
end

local function seen_at(tick: number): Seen
	local known = S.seen[tick]
	if known then
		return known
	end
	local seen: Seen = { mine = nil, hurt = false, gained = false, npcs = {} }
	S.seen[tick] = seen
	return seen
end

local function started(key: number, animation: number): boolean
	local before = S.animations[key]
	S.animations[key] = animation
	return before ~= nil and before ~= animation and animation ~= -1
end

local function combat_xp(state: Host.ClientState): number
	local total = 0
	for _, skill in ipairs(state.skills or {}) do
		if COMBAT_SKILLS[skill.name] then
			total += skill.xp
		end
	end
	return total
end

local function new_hit(me: PlayerInfo): boolean
	local before = S.splats
	local now: { [number]: number } = {}
	local hit = false
	for _, splat in ipairs((Host.player_hitsplats({ me.index }) or {})[me.index] or {}) do
		now[splat.slot] = splat.cycle
		hit = hit or (before ~= nil and before[splat.slot] ~= splat.cycle and Player.HIT_KINDS[splat.kind] == true)
	end
	S.splats = now
	return hit
end

local function is_swing(seen: Seen): boolean
	local known = swings[S.weapon]
	return seen.mine ~= nil and known ~= nil and known[seen.mine] == true
end

local function attack_vote(seen: Seen): number
	if is_swing(seen) then
		if not seen.hurt then
			return -1
		end
		return if #S.fight.attackers == 1 then 1 else 0
	end
	return if seen.hurt or seen.mine ~= nil then 1 else 0
end

local function learn(seen: Seen)
	if seen.mine ~= nil and seen.gained then
		swings[S.weapon] = swings[S.weapon] or {}
		swings[S.weapon][seen.mine] = true
	end
	if swings[S.weapon] == nil then
		return
	end
	local vote = attack_vote(seen)
	for _, start in ipairs(seen.npcs) do
		local key = `{start.id}/{start.animation}`
		local count = votes[key] or 0
		if math.abs(count) < SURE_VOTES then
			votes[key] = count + vote
		end
	end
end

local function note_attack(who: number, rhythm: string, tick: number)
	local last = lasts[who]
	if last ~= nil and tick > last then
		local gap = tick - last
		if gap >= GAP_TICKS.min and gap <= GAP_TICKS.max then
			local counts = gaps[rhythm] or {}
			counts[gap] = (counts[gap] or 0) + 1
			gaps[rhythm] = counts
		end
	end
	lasts[who] = tick
end

local function note_attacks(tick: number)
	local seen = S.seen[tick]
	if seen == nil then
		return
	end
	if is_swing(seen) then
		note_attack(ME, S.weapon, tick)
	end
	for _, start in ipairs(seen.npcs) do
		if (votes[`{start.id}/{start.animation}`] or 0) > 0 then
			note_attack(start.index, tostring(start.id), tick)
		end
	end
end

local function next_tick(tick: number)
	local before = S.tick
	S.tick = tick
	if before == nil then
		return
	end
	S.tick_at = time()
	if tick < before then
		table.clear(lasts)
		table.clear(S.seen)
		return
	end
	for at, seen in pairs(S.seen) do
		if at < tick then
			learn(seen)
			note_attacks(at)
			S.seen[at] = nil
		end
	end
end

local function since_tick(): number
	local at = S.tick_at
	return if at then time() - at else 0
end

local function observe(): number?
	local state = Host.game_state()
	local tick = state.tick_count
	if tick == nil then
		return nil
	end
	if tick ~= S.tick then
		next_tick(tick)
	end
	local me = Players.me()
	if me == nil then
		return nil
	end
	local seen = seen_at(if since_tick() > NEXT_TICK_MS then tick + 1 else tick)

	local xp = combat_xp(state)
	seen.gained = seen.gained or (S.xp ~= nil and xp > S.xp)
	S.xp = xp
	if started(ME, me.animation) then
		seen.mine = me.animation
	end
	seen.hurt = new_hit(me) or seen.hurt

	local attackers: { Host.Npc } = {}
	for _, npc in ipairs(Host.npcs() or {}) do
		if npc.interacting_player == me.index then
			table.insert(attackers, npc)
			if started(npc.index, npc.animation) then
				table.insert(seen.npcs, { index = npc.index, id = npc.id, animation = npc.animation })
			end
		end
	end
	S.fight = { me = me, attackers = attackers }
	return tick
end

local function attack_speed(rhythm: string): number?
	local counts = gaps[rhythm]
	for gap = GAP_TICKS.min, GAP_TICKS.max do
		if counts ~= nil and (counts[gap] or 0) >= SURE_GAPS then
			return gap
		end
	end
	return nil
end

local function due(who: number, rhythm: string, tick: number): boolean
	local last, speed = lasts[who], attack_speed(rhythm)
	return last == nil or speed == nil or tick >= last + speed
end

local function needed(tick: number, attack: boolean, defence: boolean): boolean
	local me = S.fight.me
	if attack and me and me.target_state == Player.INTERACTING and me.interacting_npc >= 0 then
		if due(ME, S.weapon, tick) then
			return true
		end
	end
	if defence then
		for _, npc in ipairs(S.fight.attackers) do
			if due(npc.index, tostring(npc.id), tick) then
				return true
			end
		end
	end
	return false
end

local function rests(): boolean
	if S.resting > 0 then
		S.resting -= 1
		if S.resting == 0 then
			S.burst = roll(PrayerFlick.BURST_TICKS)
			Log.log(TAG, "Flicking every tick again")
		end
		return true
	end
	local left = (S.burst or roll(PrayerFlick.BURST_TICKS)) - 1
	S.burst = left
	if left > 0 then
		return false
	end
	S.resting = roll(PrayerFlick.REST_TICKS)
	Log.log(TAG, `Resting: only flicking for attacks for {S.resting} ticks`)
	return true
end

local function orb(): Host.Widget?
	local w = Host.widget(Prayer.ORB_GROUP, Prayer.ORB)
	return if w ~= nil and not w.hidden then w else nil
end

local function click(at: Point)
	Host.click_async(math.round(at.x), math.round(at.y), "left", Random.int(PRESS_MS[1], PRESS_MS[2]))
end

local function count_miss(active: boolean)
	if active == S.on then
		S.misses = math.max(0, S.misses - MISS_DECAY)
		S.settling = false
		if S.misses == 0 then
			S.tried = 1
		end
		return
	end
	if S.settling then
		S.settling = false
		return
	end
	S.on = active
	S.misses += 1
	if S.misses >= PrayerFlick.MAX_MISSES then
		S.misses = 0
		if S.tried < #PrayerFlick.OFFSETS_MS then
			S.misses = 1
			S.tried += 1
			S.offset = S.offset % #PrayerFlick.OFFSETS_MS + 1
			Log.log(TAG, `The clicks miss their tick: flicking {PrayerFlick.OFFSETS_MS[S.offset]} ms later in it`)
			return
		end
		S.tried = 1
		S.paused = roll(PrayerFlick.PAUSE_TICKS)
		Log.log(TAG, `The clicks keep missing their tick, leaving the prayers on for {S.paused} ticks`)
	end
end

local function act(tick: number, options: Options)
	note_attacks(tick)
	if Mouse.busy() then
		return
	end
	count_miss(Prayer.is_quick_active())
	local w = orb()
	if w == nil then
		return
	end
	local at = Mouse.position()
	if at == nil or not Box.contains(Box.from_area(w), at) then
		if S.on then
			Mouse.move_async(w)
		else
			Mouse.click_async(w)
			S.on = true
		end
		return
	end

	local mode: Mode = if type(options.mode) == "function" then options.mode() else options.mode or "one_tick"
	local attack, defence = options.attack ~= false, options.defence ~= false
	if mode == "one_tick" and options.rest ~= false and S.paused == 0 and rests() then
		mode, attack, defence = "lazy", true, true
	end

	local wanted = true
	if S.paused > 0 then
		S.paused -= 1
	elseif mode == "lazy" then
		wanted = needed(tick + 1, attack, defence)
	elseif S.on and options.hold and options.hold(tick) then
		return
	elseif S.on then
		local start = PLAN_MS.from + PrayerFlick.OFFSETS_MS[S.offset]
		Host.sleep_async(math.max(0, start - since_tick()) + Random.int(DELAY_MS[1], DELAY_MS[2]))
		click(at)
		if options.late and options.late() then
			S.on = false
			return
		end
		Host.sleep_async(Random.int(GAP_MS[1], GAP_MS[2]))
		click(at)
		return
	end
	if wanted ~= S.on then
		Host.sleep_async(Random.int(DELAY_MS[1], DELAY_MS[2]))
		click(at)
		S.on = wanted
		S.settling = mode == "one_tick"
	end
end

local function begin()
	local worn = Wornitems.worn()
	local weapon = if worn then worn.weapon else nil
	S.weapon = `weapon {if weapon then weapon.id else -1}`
	S.tick, S.tick_at, S.splats, S.xp = nil, nil, nil, nil
	S.on, S.misses, S.settling = true, 0, false
	table.clear(S.seen)
	table.clear(S.animations)
end

local function has_points(): boolean
	return (Prayer.points() or 0) > 0
end

local function leave_on(): boolean
	Mouse.wait()
	if not has_points() then
		return false
	end
	if not S.on then
		local w = orb()
		if w == nil then
			return false
		end
		Mouse.click_async(w)
		Mouse.wait()
		S.on = true
	end
	return Widgets.wait_until(Prayer.is_quick_active, SETTLE_MS)
end

function PrayerFlick.wait_while(condition: () -> boolean, options: Options?): boolean
	local opts: Options = options or {}
	if opts.attack == false and opts.defence == false then
		error("PrayerFlick.wait_while: attack and defence can't both be false", 2)
	end
	if not has_points() or not Prayer.set_quick_active(true) then
		return false
	end
	begin()
	local checked_at = -math.huge
	local planned: number? = nil
	while has_points() do
		local tick = observe()
		if tick == nil then
			return false
		end
		if opts.interrupt and opts.interrupt() then
			Mouse.cancel()
			return Prayer.is_quick_active()
		end
		if time() - checked_at >= PrayerFlick.CHECK_MS then
			checked_at = time()
			if not condition() then
				break
			end
		end
		local since = since_tick()
		if planned ~= tick and since >= PLAN_MS.from and since <= PLAN_MS.to and not Mouse.busy() then
			planned = tick
			act(tick, opts)
		end
		Host.sleep(POLL_MS)
	end
	return leave_on()
end

type Toggle = { prayer: Prayer.Info, on: boolean }
type Tab = {
	attack: { Prayer.Info },
	protection: { Prayer.Info },
	guard: Prayer.Info?,
	queue: { Toggle },
	held: { [string]: boolean },
}

local clicked: { [string]: { prayer: Prayer.Info, on: boolean, at: number } } = {}
local tab_misses, tab_paused = 0, 0

local function infos(prayers: { Prayer.PrayerRef }): { Prayer.Info }
	local list: { Prayer.Info } = {}
	for _, ref in ipairs(prayers) do
		local p = Prayer.prayer(ref)
		if p then
			table.insert(list, p)
		end
	end
	return list
end

local function shows(p: Prayer.Info): boolean
	local last = clicked[p.key]
	if last and time() - last.at < PrayerFlick.LANDS_MS then
		return last.on
	end
	return Prayer.is_on(p)
end

function PrayerFlick.is_on(prayer: Prayer.PrayerRef): boolean
	local p = Prayer.prayer(prayer)
	return p ~= nil and shows(p)
end

local function count_tab_misses()
	for key, last in pairs(clicked) do
		if time() - last.at >= PrayerFlick.LANDS_MS then
			clicked[key] = nil
			if Prayer.is_on(last.prayer) == last.on then
				tab_misses = math.max(0, tab_misses - MISS_DECAY)
			else
				tab_misses += 1
			end
		end
	end
	if tab_misses >= PrayerFlick.MAX_MISSES then
		tab_misses, tab_paused = 0, roll(PrayerFlick.PAUSE_TICKS)
		Log.log(TAG, `The clicks keep missing their tick, leaving the prayers on for {tab_paused} ticks`)
	end
end

local function plan_tab(tab: Tab, tick: number, options: TabOptions)
	note_attacks(tick)
	count_tab_misses()
	table.clear(tab.queue)
	local paused = tab_paused > 0
	tab_paused = math.max(0, tab_paused - 1)
	local offs: { Toggle } = {}
	if options.defence then
		local ref = options.defence(tick + 1)
		local guard = if ref ~= nil then Prayer.prayer(ref) else nil
		tab.guard = guard or tab.guard
		if guard == nil and paused then
			guard = tab.guard
		end
		if guard then
			if not shows(guard) then
				table.insert(tab.queue, { prayer = guard, on = true })
			end
		else
			for _, p in ipairs(tab.protection) do
				if shows(p) then
					table.insert(offs, { prayer = p, on = false })
				end
			end
		end
	end
	local swinging = paused or needed(tick + 1, true, false)
	for _, p in ipairs(tab.attack) do
		local held = tab.held[p.key]
		tab.held[p.key] = nil
		local wanted = swinging or held == true
		if shows(p) == wanted then
			continue
		end
		if held == nil and not paused and options.late and options.late(wanted) then
			tab.held[p.key] = wanted
		else
			table.insert(if wanted then tab.queue else offs, { prayer = p, on = wanted })
		end
	end
	table.move(offs, 1, #offs, #tab.queue + 1, tab.queue)
end

local function click_toggle(tab: Tab, toggle: Toggle)
	local w = Prayer.widget(toggle.prayer)
	if w and not w.hidden and Mouse.click_async(w) then
		if toggle.on and table.find(tab.protection, toggle.prayer) then
			for _, p in ipairs(tab.protection) do
				clicked[p.key] = nil
			end
		end
		clicked[toggle.prayer.key] = { prayer = toggle.prayer, on = toggle.on, at = time() }
	end
end

local function click_next(tab: Tab)
	if since_tick() > PrayerFlick.TAB_LAST_MS then
		table.clear(tab.queue)
		return
	end
	local toggle = table.remove(tab.queue, 1)
	if toggle then
		click_toggle(tab, toggle)
	end
end

local function leave_tab_on(tab: Tab, tick: number, options: TabOptions)
	Mouse.wait()
	if not has_points() or not Prayer.is_open() then
		return
	end
	local on: { Prayer.Info } = table.clone(tab.attack)
	if options.defence then
		local guard: Prayer.Info? = nil
		for ahead = 1, PrayerFlick.LOOK_AHEAD_TICKS do
			local ref = options.defence(tick + ahead)
			guard = if ref ~= nil then Prayer.prayer(ref) else nil
			if guard then
				break
			end
		end
		guard = guard or tab.guard
		if guard then
			table.insert(on, 1, guard)
		end
	end
	for _, p in ipairs(on) do
		if not shows(p) then
			click_toggle(tab, { prayer = p, on = true })
			Mouse.wait()
		end
	end
end

function PrayerFlick.tab_while(condition: () -> boolean, options: TabOptions): boolean
	local attack: { Prayer.PrayerRef } = {}
	if options.attack ~= nil then
		local given: any = options.attack
		attack = if type(given) == "table" and given.key == nil then given else { given }
	end
	if options.defence == nil and #attack == 0 then
		error("PrayerFlick.tab_while: give it a defence, an attack or both", 2)
	end
	local tab: Tab = {
		attack = infos(attack),
		protection = infos(PrayerFlick.PROTECTION :: any),
		guard = nil,
		queue = {},
		held = {},
	}
	table.clear(clicked)
	begin()
	local checked_at = -math.huge
	local planned: number? = nil
	while has_points() do
		local tick = observe()
		if tick == nil then
			Mouse.wait()
			return false
		end
		if options.interrupt and options.interrupt() then
			Mouse.cancel()
			return true
		end
		if time() - checked_at >= PrayerFlick.CHECK_MS then
			checked_at = time()
			if not condition() then
				leave_tab_on(tab, tick, options)
				return true
			end
		end
		if not Mouse.busy() then
			local since = since_tick()
			if not Prayer.is_open() then
				if not Prayer.open() then
					return false
				end
			elseif planned ~= tick and since >= PLAN_MS.from and since <= PLAN_MS.to then
				planned = tick
				plan_tab(tab, tick, options)
				Host.sleep_async(Random.int(0, DELAY_MS[2]))
			else
				click_next(tab)
			end
		end
		Host.sleep(POLL_MS)
	end
	Mouse.wait()
	return false
end

return PrayerFlick
