--!strict
local Handoff = require("@volcren/handoff")
local Host = require("@volcren/host")
local House = require("@volcren/house")
local Log = require("@volcren/log")
local Magic = require("@volcren/magic")
local Npcs = require("@volcren/npcs")
local Objects = require("@volcren/objects")
local OccultAltar = require("@volcren/occult_altar")
local Quests = require("@volcren/quests")
local Transports = require("@volcren/transports")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local Spellbook = {}

export type Book = OccultAltar.Book
export type Place = { name: string, book: Book, option: string, object: number?, tile: Host.NavTile }
type Target = { name: string, book: Book?, place: Place?, uses: number }

Spellbook.Book = OccultAltar.Book
Spellbook.QUESTS = {
	ancient = "Desert Treasure I",
	lunar = "Lunar Diplomacy",
} :: { [string]: string }
Spellbook.PLACES = {
	{
		name = "the Ancient Pyramid's altar",
		book = "ancient",
		option = "Pray-at",
		object = 6552,
		tile = { x = 3232, y = 9311, plane = 0 },
	},
	{
		name = "the Astral Altar",
		book = "lunar",
		option = "Pray",
		object = 34771,
		tile = { x = 2157, y = 3863, plane = 0 },
	},
	{ name = "Tyss", book = "arceuus", option = "Spellbook", tile = { x = 1713, y = 3883, plane = 0 } },
} :: { Place }
Spellbook.HOUSE_ALTARS = {
	ancient_altar = "ancient",
	lunar_altar = "lunar",
	dark_altar = "arceuus",
} :: { [string]: Book }
Spellbook.OCCULT = "occult_altar"
Spellbook.VENERATE = "Venerate"
Spellbook.USE_TICKS = 5
Spellbook.NEAR = 5
Spellbook.LOAD_TIMEOUT_MS = 5000
Spellbook.STILL_MS = 1200
Spellbook.SWAP_TIMEOUT_MS = 8000
Spellbook.POLL_MS = 100

function Spellbook.unlocked(book: Book): boolean
	local quest = Spellbook.QUESTS[book]
	return quest == nil or Quests.is_complete(quest)
end

local function uses(altar: Book, wanted: Book): number?
	if not Spellbook.unlocked(altar) then
		return nil
	elseif altar == wanted then
		return 1
	elseif wanted ~= "standard" then
		return nil
	end
	return if Magic.is_spellbook(altar) then 1 else 2
end

local function targets(wanted: Book): { Target }
	local found: { Target } = {}
	if House.seen(Spellbook.OCCULT) then
		table.insert(found, { name = "the house's Occult altar", book = nil, place = nil, uses = 1 })
	end
	for kind, book in pairs(Spellbook.HOUSE_ALTARS) do
		local count = if House.seen(kind) then uses(book, wanted) else nil
		if count then
			table.insert(
				found,
				{ name = `the house's {House.FURNITURE[kind][1]}`, book = book, place = nil, uses = count }
			)
		end
	end
	for _, place in ipairs(Spellbook.PLACES) do
		local count = uses(place.book, wanted)
		if count then
			table.insert(found, { name = place.name, book = place.book, place = place, uses = count })
		end
	end
	return found
end

local function nearest(wanted: Book, failed: { [string]: boolean }): Target?
	local here = Walker.here()
	if here == nil then
		return nil
	end
	local open: { Target } = {}
	local tiles: { Host.NavTile } = {}
	for _, target in ipairs(targets(wanted)) do
		if not failed[target.name] then
			table.insert(open, target)
			table.insert(tiles, if target.place then target.place.tile else House.TILE)
		end
	end
	if #open == 0 then
		return nil
	end
	local inside = House.inside()
	local costs = Transports.costs(here, tiles :: { any })
	local best: Target?, best_ticks = nil, math.huge
	for i, target in ipairs(open) do
		local ticks = (if inside and target.place == nil then 0 else costs[i]) + target.uses * Spellbook.USE_TICKS
		if ticks < best_ticks then
			best, best_ticks = target, ticks
		end
	end
	return best
end

local function stand_still()
	Transports.settle()
	local tile, since = Host.server_tile(), Host.time()
	Widgets.wait_within(function(): boolean
		local now = Host.server_tile()
		if now == nil or tile == nil or now.x ~= tile.x or now.y ~= tile.y then
			tile, since = now, Host.time()
		end
		return Host.time() - since >= Spellbook.STILL_MS
	end, Spellbook.LOAD_TIMEOUT_MS, Spellbook.POLL_MS)
end

local function travel(target: Target): string?
	local place = target.place
	if place == nil then
		if not House.enter() then
			return "couldn't get into the house"
		end
		House.survey()
		return nil
	end
	local options: Walker.WalkOptions = { near = Spellbook.NEAR, plane = place.tile.plane }
	local ok, reached = pcall(Walker.walk, { x = place.tile.x, y = place.tile.y }, options)
	if ok and reached then
		stand_still()
		return nil
	end
	return if ok then `couldn't walk to {target.name}` else tostring(reached)
end

local function click(target: Target): boolean
	local place = target.place
	if place == nil then
		for kind, book in pairs(Spellbook.HOUSE_ALTARS) do
			if book == target.book then
				local altar = House.reach(House.FURNITURE[kind])
				return altar ~= nil and Objects.approach(altar, Spellbook.VENERATE)
			end
		end
		return false
	end
	local altar: Host.Loc?, npc: Host.Npc? = nil, nil
	Widgets.wait_within(function(): boolean
		if place.object then
			altar = Objects.nearest(place.object, place.tile)
		else
			npc = Npcs.nearest(place.name, place.tile)
		end
		return altar ~= nil or npc ~= nil
	end, Spellbook.LOAD_TIMEOUT_MS, Spellbook.POLL_MS)
	if altar then
		return Objects.approach(altar, place.option)
	end
	return npc ~= nil and Npcs.approach(npc, place.option)
end

local function use(target: Target, wanted: Book): string?
	local altar_book = target.book
	if altar_book == nil then
		local altar = House.reach(House.FURNITURE[Spellbook.OCCULT])
		if altar == nil then
			return "this house has no Occult altar"
		end
		local swapped, why = OccultAltar.swap(wanted, nil, altar)
		return if swapped then nil else why or "the swap didn't work"
	end
	for _ = 1, target.uses do
		local before = Magic.spellbook()
		if not click(target) then
			return `couldn't use {target.name}`
		end
		local changed = Widgets.wait_within(function(): boolean
			return Magic.spellbook() ~= before
		end, Spellbook.SWAP_TIMEOUT_MS, Spellbook.POLL_MS)
		if not changed then
			return `the spellbook didn't change at {target.name}`
		end
		if Magic.is_spellbook(wanted) then
			return nil
		end
	end
	return `{target.name} didn't give the {wanted} spellbook`
end

function Spellbook.swap(book: Book): (boolean, string?)
	if Magic.is_spellbook(book) then
		return true, nil
	end
	if not Spellbook.unlocked(book) then
		return false, `the {book} spellbook needs {Spellbook.QUESTS[book]}`
	end
	local settled, unsettled = Handoff.settle()
	if not settled then
		return false, unsettled
	end
	if House.inside() then
		House.survey()
	end
	local failed: { [string]: boolean } = {}
	local why: string? = nil
	while true do
		local target = nearest(book, failed)
		if target == nil then
			return false, why or `no way to an altar for the {book} spellbook`
		end
		Log.log("Spellbook", `Swapping to {book} at {target.name}`)
		why = travel(target) or use(target, book)
		if why == nil then
			return true, nil
		end
		Log.log("Spellbook", why)
		failed[target.name] = true
	end
end

return Spellbook
