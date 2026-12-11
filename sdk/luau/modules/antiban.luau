--!strict
local Host = require("@volcren/host")
local sleep = Host.sleep
local Biometrics = require("@volcren/biometrics")
local Camera = require("@volcren/camera")
local GameState = require("@volcren/game_state")
local Log = require("@volcren/log")
local Login = require("@volcren/login")
local Logout = require("@volcren/logout")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")

local Antiban = {}

Antiban.SECOND = 1000

Antiban.MINUTE = 60 * Antiban.SECOND
Antiban.HOUR = 60 * Antiban.MINUTE
Antiban.DAY = 24 * Antiban.HOUR

local SECONDS_PER_DAY = 86400
local CALLBACK_MS = 5 * Antiban.SECOND
local SLEEP_CALLBACK_MS = 5 * Antiban.MINUTE

export type Task = {
	method: (async: boolean?) -> (),
	async: boolean?,
	interval: number,
	std_var: number,
	next: number,
}

export type Scope = "game" | "outside" | "any"

export type AsyncTask = {
	method: (async: boolean?) -> (),
	scope: Scope,
	interval: number,
	std_var: number,
	next: number,
}

export type Break = {
	interval: number,
	length: number,
	std_var: number,
	logout_chance: number,
	logs_out: boolean?,
	next: number,
	key: string?,
}

export type Sleep = {
	time: string,
	length: number,
	std_var: number,
	logout_chance: number,
	logs_out: boolean?,
	next: number,
	key: string?,
}

export type Countdown = {
	finish: number,
}

Antiban.tasks = {} :: { Task }
Antiban.walk_tasks = {} :: { Task }
Antiban.async_tasks = {} :: { AsyncTask }
Antiban.breaks = {} :: { Break }
Antiban.sleeps = {} :: { Sleep }
Antiban.doing_antiban = false

Antiban.zoom = { min = Camera.ZOOM_MIN, max = Camera.ZOOM_MAX }
Antiban.pitch = { min = Camera.PITCH_MIN, max = Camera.PITCH_MAX }

Antiban.on_start_task = nil :: ((task: Task) -> ())?
Antiban.on_finish_task = nil :: ((task: Task) -> ())?
Antiban.on_start_break = nil :: ((task: Break) -> ())?
Antiban.on_finish_break = nil :: ((task: Break) -> ())?
Antiban.on_start_sleep = nil :: ((task: Sleep) -> ())?
Antiban.on_finish_sleep = nil :: ((task: Sleep) -> ())?
Antiban.on_breaking = nil :: ((task: Break, countdown: Countdown) -> ())?
Antiban.on_sleeping = nil :: ((task: Sleep, countdown: Countdown) -> ())?

local paused_total = 0
local paused_at: number? = nil
local resumed = false

local function running_ms(): number
	local now = Host.time()
	local paused = paused_total
	if paused_at ~= nil then
		paused += now - paused_at
	end
	return now - paused
end

local function pause_clock(): boolean
	if paused_at ~= nil then
		return false
	end
	paused_at = Host.time()
	return true
end

local function resume_clock(paused_here: boolean)
	local since = paused_at
	if not paused_here or since == nil then
		return
	end
	paused_total += Host.time() - since
	paused_at = nil
end

local function paused(fn: () -> ())
	local here = pause_clock()
	fn()
	resume_clock(here)
end

local function around(interval: number, std_var: number): number
	return math.abs(Random.gauss(interval, interval * std_var))
end

local PUBLISH_MS = 30 * Antiban.SECOND
local last_published = -PUBLISH_MS

local function publish(force: boolean?, active: Host.ActiveBreak?)
	local now = Host.time()
	if not force and now - last_published < PUBLISH_MS then
		return
	end
	last_published = now
	local running = running_ms()
	local clock = Host.clock()
	local breaks: { Host.PlannedBreak } = {}
	for i, task in Antiban.breaks do
		table.insert(breaks, { remaining = math.max(0, task.next - running), length = task.length, index = i - 1 })
	end
	local sleeps: { Host.PlannedBreak } = {}
	for i, task in Antiban.sleeps do
		local remaining = math.max(0, task.next - running)
		table.insert(sleeps, {
			remaining = remaining,
			length = task.length,
			at = (clock + remaining / Antiban.SECOND) % SECONDS_PER_DAY,
			index = i - 1,
		})
	end
	Host.report_breaks({ breaks = breaks, sleeps = sleeps, active = active })
end

local function format_ms(ms: number): string
	local total = math.max(0, math.floor(ms / Antiban.SECOND + 0.5))
	return string.format("%02d:%02d:%02d", total // 3600, total % 3600 // 60, total % 60)
end

local function logged_in(): boolean
	local state = Host.game_state()
	return state.game_state == GameState.LOGGED_IN
end

local function clock_seconds(value: string): number
	local h, m, s = string.match(value, "^(%d%d?):(%d%d)(:?%d*)$")
	assert(h ~= nil and m ~= nil and s ~= nil, `sleep time must be HH:MM or HH:MM:SS, not {value}`)
	local seconds = (tonumber(h) or 0) * 3600 + (tonumber(m) or 0) * 60
	local secs = string.gsub(s, ":", "")
	return seconds + (tonumber(secs) or 0)
end

function Antiban.time_running_at_clock(value: string, randomness: number?): number
	local target = clock_seconds(value)
	local diff = target - Host.clock()
	if diff < 0 then
		diff += SECONDS_PER_DAY
	end
	local offset = math.abs(Random.gauss(0, (randomness or 0.1) * Antiban.DAY / 2))
	return running_ms() + math.floor(diff * Antiban.SECOND) + math.floor(offset)
end

local function first_due(interval: number, std_var: number): number
	return running_ms() + Random.float(0, math.floor(around(interval, std_var)))
end

local function set_range(
	range: { min: number, max: number },
	low: number,
	high: number,
	min_percent: number,
	max_percent: number
)
	local span = high - low
	range.min = math.round(low + span * math.clamp(min_percent, 0, 100) / 100)
	range.max = math.round(low + span * math.clamp(max_percent, 0, 100) / 100)
end

function Antiban.set_zoom_range(min_percent: number, max_percent: number)
	set_range(Antiban.zoom, Camera.ZOOM_MIN, Camera.ZOOM_MAX, min_percent, max_percent)
end

function Antiban.zoom_range(): { min: number, max: number }
	local Sailing = require("@volcren/sailing")
	return if Sailing.is_aboard() then Sailing.zoom else Antiban.zoom
end

function Antiban.set_pitch_range(min_percent: number, max_percent: number)
	set_range(Antiban.pitch, Camera.PITCH_MIN, Camera.PITCH_MAX, min_percent, max_percent)
end

local function new_task(method: (async: boolean?) -> (), interval: number, randomness: number?, async: boolean?): Task
	local std_var = randomness or 0.2
	return {
		method = method,
		async = async,
		interval = interval,
		std_var = std_var,
		next = first_due(interval, std_var),
	}
end

function Antiban.add_task(method: (async: boolean?) -> (), interval: number, randomness: number?, async: boolean?)
	table.insert(Antiban.tasks, new_task(method, interval, randomness, async))
end

function Antiban.add_walk_task(method: (async: boolean?) -> (), interval: number, randomness: number?, async: boolean?)
	table.insert(Antiban.walk_tasks, new_task(method, interval, randomness, async))
end

function Antiban.add_async_task(method: (async: boolean?) -> (), interval: number, randomness: number?, scope: Scope?)
	local std_var = randomness or 0.2
	local task: AsyncTask = {
		method = method,
		scope = scope or "any",
		interval = interval,
		std_var = std_var,
		next = first_due(interval, std_var),
	}
	table.insert(Antiban.async_tasks, task)
end

function Antiban.delay_tasks(ms: number)
	for _, list in { Antiban.tasks, Antiban.walk_tasks, Antiban.async_tasks } do
		for _, task in list do
			task.next += ms
		end
	end
end

local BREAK_LOGOUT_BASE = { { 2, 0.01 }, { 5, 0.02 }, { 10, 0.05 } }
local BREAK_LOGOUT_LONG = 0.5
local BREAK_STD_VAR = 0.33
local SLEEP_STD_VAR = 0.1

local function round2(value: number): number
	return math.floor(value * 100 + 0.5) / 100
end

local function auto_break_logout(length: number): number
	for _, step in BREAK_LOGOUT_BASE do
		if length <= step[1] * Antiban.MINUTE then
			return step[2]
		end
	end
	return math.min(1, round2(BREAK_LOGOUT_LONG * Biometrics.random_double(1.3)))
end

function Antiban.apply_skips(): boolean
	local skipped = false
	for _, skip in Host.antiban_skips() do
		local task: (Break | Sleep)? = if skip.kind == "break"
			then Antiban.breaks[skip.index + 1]
			else Antiban.sleeps[skip.index + 1]
		if task ~= nil then
			skipped = true
			repeat
				if skip.kind == "break" then
					task.next += around((task :: Break).interval, task.std_var)
				else
					task.next += Antiban.DAY
				end
			until task.next > running_ms()
			Log.log("Antiban", `Skipped the next {skip.kind}`)
		end
	end
	if skipped then
		publish(true)
	end
	return skipped
end

local config_version = -1

function Antiban.sync_config(): boolean
	local skipped = Antiban.apply_skips()
	local config = Host.antiban_config()
	if config.version == config_version then
		return skipped
	end
	config_version = config.version

	local old_breaks, old_sleeps = Antiban.breaks, Antiban.sleeps
	local breaks: { Break } = {}
	local sleeps: { Sleep } = {}
	if config.breaks_enabled then
		for i, cfg in config.breaks do
			local key = `{cfg.interval}|{cfg.length}|{cfg.randomness}|{cfg.logout_chance}`
			local old = old_breaks[i]
			if old ~= nil and old.key == key then
				table.insert(breaks, old)
			else
				local std_var = cfg.randomness or BREAK_STD_VAR
				local task: Break = {
					interval = cfg.interval,
					length = cfg.length,
					std_var = std_var,
					logout_chance = cfg.logout_chance or auto_break_logout(cfg.length),
					next = running_ms() + around(cfg.interval, std_var),
					key = key,
				}
				if old ~= nil and old.interval == cfg.interval and old.std_var == std_var then
					task.next = old.next
				end
				table.insert(breaks, task)
			end
		end
	end
	if config.sleeps_enabled then
		for i, cfg in config.sleeps do
			local key = `{cfg.time}|{cfg.length}|{cfg.randomness}|{cfg.logout_chance}`
			local old = old_sleeps[i]
			if old ~= nil and old.key == key then
				table.insert(sleeps, old)
			else
				local time = cfg.time or Biometrics.sleep_hour()
				local std_var = cfg.randomness or SLEEP_STD_VAR
				local task: Sleep = {
					time = time,
					length = cfg.length or Biometrics.sleep_length() * Antiban.HOUR,
					std_var = std_var,
					logout_chance = cfg.logout_chance or math.min(1, round2(0.8 * Biometrics.random_double(1.3))),
					next = Antiban.time_running_at_clock(time, std_var),
					key = key,
				}
				if old ~= nil and old.time == time and old.std_var == std_var then
					task.next = old.next
				end
				table.insert(sleeps, task)
			end
		end
	end
	Antiban.breaks, Antiban.sleeps = breaks, sleeps
	if not resumed then
		resumed = true
		local plan = Host.antiban_resume()
		if plan then
			local running = running_ms()
			for _, planned in plan.breaks do
				local task = breaks[(planned.index or 0) + 1]
				if task then
					task.next = running + planned.remaining
				end
			end
			for _, planned in plan.sleeps do
				local task = sleeps[(planned.index or 0) + 1]
				if task then
					task.next = running + planned.remaining
				end
			end
		end
	end
	publish(true)
	return true
end

function Antiban.task_on(id: string): boolean
	return table.find(Host.antiban_config().tasks_off, id) == nil
end

function Antiban.lose_focus(): boolean
	local conn = Host.connection()
	local x = if Random.chance(0.5) then conn.width + Random.int(5, 40) else -Random.int(5, 40)
	local y = Random.int(0, conn.height)
	Mouse.move({ x = x, y = y })
	return true
end

local function do_tasks(list: { Task }): boolean
	local ran = false
	for _, task in list do
		if running_ms() >= task.next then
			ran = true
			paused(function()
				local start, finish = Antiban.on_start_task, Antiban.on_finish_task
				if start then
					start(task)
				end
				task.method(task.async)
				task.next = running_ms() + math.floor(around(task.interval, task.std_var))
				if finish then
					finish(task)
				end
			end)
		end
	end
	return ran
end

function Antiban.do_task(): boolean
	return do_tasks(Antiban.tasks)
end

function Antiban.do_walk_task(): boolean
	return do_tasks(Antiban.walk_tasks)
end

function Antiban.do_async_tasks(scope: "game" | "outside"): boolean
	if Mouse.busy() then
		return false
	end
	local now = running_ms()
	for _, task in Antiban.async_tasks do
		if now >= task.next and (task.scope == scope or task.scope == "any") then
			task.method(true)
			task.next = running_ms() + math.floor(around(task.interval, task.std_var))
			return true
		end
	end
	return false
end

local function countdown_of(task: Break | Sleep): Countdown
	return { finish = Host.time() + math.floor(math.abs(Random.gauss(task.length, task.length * task.std_var))) }
end

local function rolls_logout(task: Break | Sleep): boolean
	if task.logs_out == nil then
		task.logs_out = Random.chance(task.logout_chance)
	end
	return task.logs_out :: boolean
end

local function maybe_logout(task: Break | Sleep)
	local logs_out = rolls_logout(task)
	task.logs_out = nil
	if logs_out then
		Log.log("Antiban", "Logging out.")
		local ok = Logout.logout()
		if not ok then
			Log.log("Antiban", `Logout failed`)
		end
	end
end

function Antiban.take_break(task: Break)
	paused(function()
		local countdown = countdown_of(task)
		Log.log("Antiban", `Taking a break for {format_ms(countdown.finish - Host.time())}`)
		publish(true, { kind = "break", remaining = countdown.finish - Host.time() })

		if Antiban.on_start_break then
			Antiban.on_start_break(task)
		end

		maybe_logout(task)

		if Biometrics.random_boolean(0.5) then
			Antiban.lose_focus()
		end

		local steps = 0
		repeat
			steps += 1
			local remaining = countdown.finish - Host.time()
			if steps % 12 == 0 then
				Log.log("Antiban", `Break time remaining: {format_ms(remaining)}`)
			end
			if Antiban.on_breaking then
				Antiban.on_breaking(task, countdown)
			end
			sleep(math.floor(math.max(0, math.min(countdown.finish - Host.time(), CALLBACK_MS))))
		until countdown.finish - Host.time() <= 0

		Log.log("Antiban", "Break finished")

		if Antiban.on_finish_break then
			Antiban.on_finish_break(task)
		end

		task.next = running_ms() + around(task.interval, task.std_var)
		publish(true)
	end)
end

function Antiban.take_sleep(task: Sleep)
	paused(function()
		local countdown = countdown_of(task)
		Log.log("Antiban", `Sleeping for {format_ms(countdown.finish - Host.time())}`)
		publish(true, { kind = "sleep", remaining = countdown.finish - Host.time() })

		if Antiban.on_start_sleep then
			Antiban.on_start_sleep(task)
		end

		maybe_logout(task)

		if Random.chance(0.7) then
			Antiban.lose_focus()
		end

		local next_callback = 0
		repeat
			if Host.time() > next_callback then
				Log.log("Antiban", `Sleep time remaining: {format_ms(countdown.finish - Host.time())}`)
				if Antiban.on_sleeping then
					Antiban.on_sleeping(task, countdown)
				end
				next_callback = Host.time() + SLEEP_CALLBACK_MS
			end
			sleep(math.floor(math.max(0, math.min(countdown.finish - Host.time(), CALLBACK_MS))))
		until countdown.finish - Host.time() <= 0

		Log.log("Antiban", "Sleep finished.")

		if Antiban.on_finish_sleep then
			Antiban.on_finish_sleep(task)
		end

		task.next = Antiban.time_running_at_clock(task.time, task.std_var)
		publish(true)
	end)
end

function Antiban.do_break(): boolean
	Antiban.sync_config()
	publish()
	local taken = false
	for _, task in Antiban.breaks do
		if running_ms() > task.next then
			taken = true
			Antiban.take_break(task)
		end
	end
	return taken
end

function Antiban.do_sleep(): boolean
	Antiban.sync_config()
	publish()
	local taken = false
	for _, task in Antiban.sleeps do
		if running_ms() > task.next then
			taken = true
			Antiban.take_sleep(task)
		end
	end
	return taken
end

function Antiban.break_due(): boolean
	Antiban.sync_config()
	publish()
	local now = running_ms()
	for _, list in { Antiban.breaks, Antiban.sleeps } do
		for _, task in list do
			if now > task.next then
				return true
			end
		end
	end
	return false
end

function Antiban.due_logout(): boolean
	Antiban.sync_config()
	local now = running_ms()
	for _, list in { Antiban.breaks, Antiban.sleeps } do
		for _, task in list do
			if now > task.next and rolls_logout(task) then
				return true
			end
		end
	end
	return false
end

local function exclusive(run: () -> boolean): boolean
	if Antiban.doing_antiban then
		return false
	end
	Antiban.doing_antiban = true
	local here = pause_clock()
	local done = run()
	Antiban.doing_antiban = false
	resume_clock(here)
	return done
end

function Antiban.do_antiban(check_tasks: boolean?, check_breaks: boolean?, check_sleeps: boolean?): boolean
	return exclusive(function()
		local done = false
		if check_tasks ~= false and Antiban.do_task() then
			done = true
		end
		if check_breaks ~= false and Antiban.do_break() then
			done = true
		end
		if check_sleeps ~= false and Antiban.do_sleep() then
			done = true
		end

		if not logged_in() then
			local ok = Login.sign_in()
			if not ok then
				Log.log("Antiban", `Log in failed`)
			end
		end
		return done
	end)
end

function Antiban.do_walking_antiban(): boolean
	return exclusive(Antiban.do_walk_task)
end

function Antiban.time_until_break(task: Break): string
	return format_ms(math.max(0, task.next - running_ms()))
end

function Antiban.time_until_sleep(task: Sleep): string
	return format_ms(math.max(0, task.next - running_ms()))
end

function Antiban.simulate_breaks(botting_days: number?)
	local days = botting_days or 1000
	Antiban.sync_config()
	assert(#Antiban.breaks > 0, "turn breaks on and add one in the Breaks tab before simulating breaks")
	local copies: { Break } = {}
	for i, b in Antiban.breaks do
		copies[i] = table.clone(b)
	end

	local active, inactive, prev = 0, 0, 0
	while active + inactive < days * Antiban.DAY do
		local task = copies[1]
		for _, b in copies do
			if b.next < task.next then
				task = b
			end
		end

		local length = math.abs(Random.gauss(task.length, task.length * task.std_var))
		active += task.next - prev
		inactive += length

		for _, b in copies do
			b.next += length
		end

		prev = task.next
		task.next += around(task.interval, task.std_var)
	end

	active /= days
	Log.log("Antiban", `Running for {format_ms(active)} per day, on average.`)
end

return Antiban
