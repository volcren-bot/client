--!strict
local Host = require("@volcren/host")
local LoginWorldSwitcher = require("@volcren/login_world_switcher")

export type Report = {
	world: number,
	hits: number,
	order: string,
}

export type Hidden = {
	pvp: boolean,
	high_risk: boolean,
	not_optimal: boolean,
}

export type Sort = {
	column: number,
	ascending: boolean,
}

local RANKS: { [string]: number } = { gggbbb = 1, bbbggg = 2 }
local OTHER_RANK = 3
local NEVER = bit32.bor(
	LoginWorldSwitcher.NOSAVE_MODE,
	LoginWorldSwitcher.DEADMAN,
	LoginWorldSwitcher.TOURNAMENT_WORLD,
	LoginWorldSwitcher.SEASONAL
)

local Worlds = { WORLD = 1, HITS = 2, ORDER = 3 }

function Worlds.is_optimal(order: string): boolean
	return RANKS[order] ~= nil
end

function Worlds.read(data: any): { Report }?
	if type(data) ~= "table" then
		return nil
	end
	local reports: { Report } = {}
	for _, entry in data do
		if type(entry) ~= "table" then
			return nil
		end
		local world, hits, order = entry.world_number, entry.hits, entry.stream_order
		if type(world) ~= "number" or type(hits) ~= "number" or type(order) ~= "string" then
			return nil
		end
		if string.match(order, "^[bg]+$") and #order == 6 then
			table.insert(reports, { world = world, hits = hits, order = order })
		end
	end
	return reports
end

local function has(types: number, wanted: number): boolean
	return bit32.band(types, wanted) ~= 0
end

local function shown(report: Report, world: Host.World?, hidden: Hidden): boolean
	if world == nil then
		return false
	end
	if has(world.types, NEVER) or not has(world.types, LoginWorldSwitcher.MEMBERS) then
		return false
	end
	if hidden.pvp and has(world.types, LoginWorldSwitcher.PVP) then
		return false
	end
	if hidden.high_risk and has(world.types, LoginWorldSwitcher.HIGH_RISK) then
		return false
	end
	return not hidden.not_optimal or Worlds.is_optimal(report.order)
end

function Worlds.list(reports: { Report }, worlds: { Host.World }, hidden: Hidden, sort: Sort): { Report }
	local known: { [number]: Host.World } = {}
	for _, world in worlds do
		known[world.id] = world
	end
	local list: { Report } = {}
	for _, report in reports do
		if shown(report, known[report.world], hidden) then
			table.insert(list, report)
		end
	end
	local function before(a: Report, b: Report): boolean
		if sort.column == Worlds.HITS and a.hits ~= b.hits then
			return a.hits < b.hits
		end
		if sort.column == Worlds.ORDER then
			local first, second = RANKS[a.order] or OTHER_RANK, RANKS[b.order] or OTHER_RANK
			if first ~= second then
				return first < second
			end
			if first ~= OTHER_RANK and a.hits ~= b.hits then
				return a.hits > b.hits
			end
		end
		return a.world < b.world
	end
	table.sort(list, function(a, b)
		if sort.ascending then
			return before(a, b)
		end
		return before(b, a)
	end)
	return list
end

return Worlds
