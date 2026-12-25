--!strict
local GameState = require("@volcren/game_state")
local Host = require("@volcren/host")
local Player = require("@volcren/player")
local Plugin = require("@volcren/plugin")
local Streams = require("./streams")
local Worlds = require("./worlds")

type Panel = Plugin.Panel

local ADDRESS = "https://www.togcrowdsourcing.com/worldinfo"
local TIMEOUT_MS = 15000
local REFRESH_MS = 60000
local RETRIES_MS = { 10000, 20000, 30000, 60000, 120000, 300000 }
local LOOK_MS = 200

local CAVE = { x1 = 3200, y1 = 9472, x2 = 3263, y2 = 9535 }
local COLOURS: { [number]: Streams.Colour } = {
	[6661] = "b",
	[6665] = "b",
	[6662] = "g",
	[6666] = "g",
}

local BLUE = 0x5fd0ff
local GREEN = 0x5fe05f
local DIM = 0x9f9f9f
local PROBLEM = 0xff5040

local reports: { Worlds.Report }? = nil
local problem: string? = nil
local loading = false
local failures = 0
local next_load = 0
local loaded_at = -REFRESH_MS

local streams = Streams.new()
local streams_world: number? = nil
local shared: string? = nil

local sort: Worlds.Sort = { column = Worlds.ORDER, ascending = true }
local picked: number? = nil
local hop_problem: string? = nil

local function load_worlds()
	if loading then
		return
	end
	loading = true
	Plugin.request({ url = ADDRESS, timeout = TIMEOUT_MS }, function(response, why)
		loading = false
		local found = if response and response.ok then Worlds.read(response.data) else nil
		if found then
			reports, problem, failures = found, nil, 0
			loaded_at = Host.time()
			next_load = math.huge
			return
		end
		failures += 1
		problem = why or if response then `the site answered {response.status}` else "no answer"
		next_load = Host.time() + RETRIES_MS[math.min(failures, #RETRIES_MS)]
	end)
end

local function share(world: number, order: string)
	shared = "Sharing..."
	Plugin.request({
		url = ADDRESS,
		method = "POST",
		headers = { ["Content-Type"] = "application/json; charset=utf-8" },
		body = `\{"world_number":{world},"stream_order":"{order}","hits":1}`,
		timeout = TIMEOUT_MS,
	}, function(response)
		shared = if response and response.ok then "Shared, thank you!" else "Couldn't share it."
		load_worlds()
	end)
end

local function placed_streams(): Streams.Placed?
	local position = Player.position()
	if position == nil then
		return nil
	end
	if position.x < CAVE.x1 or position.x > CAVE.x2 or position.y < CAVE.y1 or position.y > CAVE.y2 then
		return nil
	end
	local placed: Streams.Placed = {}
	for _, loc in Host.locs() or {} do
		local colour = COLOURS[loc.id]
		if colour then
			placed[`{loc.x},{loc.y}`] = colour
		end
	end
	return placed
end

local function current_world(): number?
	local select = Host.world_select()
	return if select then select.current else nil
end

local function watch_streams()
	local logged_in = Host.game_state().game_state == GameState.LOGGED_IN
	local placed = if logged_in then placed_streams() else nil
	local world = current_world()
	if placed == nil or world == nil or world ~= streams_world then
		if streams.placed ~= nil or world ~= streams_world then
			streams, shared = Streams.new(), nil
		end
		streams_world = world
		return
	end
	if Streams.see(streams, Host.time(), placed) then
		share(world, streams.order)
	end
end

local function coloured(order: string): { Plugin.Part }
	local parts: { Plugin.Part } = {}
	local at = 1
	while at <= #order do
		local letter = string.sub(order, at, at)
		local run = string.match(order, `^{letter}+`, at) or letter
		table.insert(parts, { text = run, color = if letter == "b" then BLUE else GREEN })
		at += #run
	end
	return parts
end

local function hop(world: number)
	local hopping, why = Plugin.hop(world)
	hop_problem = if hopping then nil else why
end

local function draw_streams(panel: Panel)
	if streams.placed == nil then
		return
	end
	panel:header("This world")
	if streams.complete then
		panel:value("Streams", streams.order)
		local note = if Worlds.is_optimal(streams.order)
			then "One of the best orders."
			else "Not one of the best orders."
		panel:label(note, { color = if Worlds.is_optimal(streams.order) then GREEN else DIM })
	else
		panel:value("Streams", streams.order .. string.rep("-", Streams.COUNT - #streams.order))
		panel:label("Watching the streams...", { color = DIM })
	end
	if shared then
		panel:label(shared, { color = DIM })
	end
	panel:gap(6)
end

local function draw_worlds(panel: Panel)
	panel:header("Worlds")
	local waited = Host.time() - loaded_at >= REFRESH_MS
	panel:button(if loading then "Loading..." elseif waited then "Refresh" else "Up to date", function()
		if waited or problem then
			load_worlds()
		end
	end)
	if problem then
		panel:label("Couldn't load the worlds:", { color = PROBLEM })
		panel:label(problem, { color = PROBLEM, font = "small" })
	end
	if reports == nil then
		return
	end
	if #reports == 0 then
		panel:label("The streams were reset this week.")
		panel:label("Visit the cave to help fill the list.")
		return
	end
	local select = Host.world_select()
	local here = current_world()
	local list = Worlds.list(reports, if select then select.worlds else {}, {
		pvp = Plugin.setting("hide_pvp") == true,
		high_risk = Plugin.setting("hide_high_risk") == true,
		not_optimal = Plugin.setting("only_optimal") == true,
	}, sort)
	local target = if picked ~= here then picked else nil
	panel:button(if target then `Hop to world {target}` else "Pick a world to hop to", function()
		if target then
			hop(target)
		end
	end)
	if hop_problem then
		panel:label(`Can't hop: {hop_problem}.`, { color = PROBLEM })
	end
	local rows: { Plugin.Row } = {}
	for _, report in list do
		local world: { Plugin.Part } =
			{ { text = tostring(report.world), color = if report.world == here then GREEN else nil } }
		table.insert(rows, {
			cells = { world, tostring(report.hits), coloured(report.order) },
			selected = report.world == picked,
		})
	end
	panel:table(
		{
			{ name = "World", width = 3, sorted = sort.column == Worlds.WORLD },
			{ name = "Hits", width = 3, sorted = sort.column == Worlds.HITS },
			{ name = "Streams", width = 4, sorted = sort.column == Worlds.ORDER },
		},
		rows,
		function(row)
			hop_problem = nil
			local world = list[row].world
			if picked == world and world ~= here then
				hop(world)
			end
			picked = world
		end,
		function(column)
			if sort.column == column then
				sort.ascending = not sort.ascending
			else
				sort = { column = column, ascending = column ~= Worlds.HITS }
			end
		end
	)
end

return Plugin.new({
	title = "Worlds",
	interval = LOOK_MS,
	update = watch_streams,
	draw = function(panel)
		if Host.time() >= next_load then
			load_worlds()
		end
		draw_streams(panel)
		draw_worlds(panel)
	end,
})
