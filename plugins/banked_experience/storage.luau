--!strict
local Calculator = require("./calculator")
local Host = require("@volcren/host")
local Plugin = require("@volcren/plugin")

type Counts = { [number]: number }

type Place = { key: string, container: number, setting: string? }

local LOGGED_IN = 30
local PLACES: { Place } = {
	{ key = "bank", container = 95 },
	{ key = "seed_vault", container = 626, setting = "seed_vault" },
	{ key = "inventory", container = 93, setting = "inventory" },
	{ key = "looting_bag", container = 516, setting = "looting_bag" },
}

local Storage = {}

local account: string? = nil
local places: { [string]: Counts } = {}

local function file_name(player: string): string
	return `items-{string.gsub(string.lower(player), "[^a-z0-9]", "_")}`
end

local function same(a: Counts?, b: Counts): boolean
	if a == nil then
		return false
	end
	for id, count in a do
		if b[id] ~= count then
			return false
		end
	end
	for id in b do
		if a[id] == nil then
			return false
		end
	end
	return true
end

local function load_places(player: string)
	places = {}
	local saved = Plugin.load(file_name(player))
	if type(saved) ~= "table" then
		return
	end
	for _, place in PLACES do
		local pairs_of = saved[place.key]
		if type(pairs_of) == "table" then
			local counts: Counts = {}
			for _, pair in pairs_of do
				counts[pair[1]] = pair[2]
			end
			places[place.key] = counts
		end
	end
end

local function save_places(player: string)
	local saved = {}
	for key, counts in places do
		local list = {}
		for id, count in counts do
			table.insert(list, { id, count })
		end
		saved[key] = list
	end
	Plugin.save(file_name(player), saved)
end

function Storage.update()
	local state = Host.game_state()
	local player = state.player_name
	if state.game_state ~= LOGGED_IN or player == nil or player == "" then
		return
	end
	if player ~= account then
		account = player
		load_places(player)
	end
	local changed = false
	for _, place in PLACES do
		local slots = Host.item_container(place.container)
		if slots then
			local counts = Calculator.counted(slots)
			if not same(places[place.key], counts) then
				places[place.key] = counts
				changed = changed or place.key ~= "inventory"
			end
		end
	end
	if changed then
		save_places(player)
	end
end

function Storage.bank_seen(): boolean
	return places.bank ~= nil
end

function Storage.owned(): Counts
	local owned: Counts = {}
	for _, place in PLACES do
		if place.setting == nil or Plugin.setting(place.setting) then
			for id, count in places[place.key] or {} do
				owned[id] = (owned[id] or 0) + count
			end
		end
	end
	return owned
end

return Storage
