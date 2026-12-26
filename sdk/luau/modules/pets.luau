--!strict
local Chat = require("@volcren/chat")
local Inventory = require("@volcren/inventory")
local Item = require("@volcren/item")
local Log = require("@volcren/log")
local Notify = require("@volcren/notify")

local NAME = "Pets"
local FOLLOWING = "You have a funny feeling like you're being followed"
local IN_BACKPACK = "You feel something weird sneaking into your backpack"
local KINDS = { Chat.MessageType.GAME, Chat.MessageType.SPAM }

local Pets = {}

local expected: { number } = {}
local held: { [number]: number } = {}
local seen: number? = nil

local function count_held()
	for _, id in ipairs(expected) do
		held[id] = Inventory.count_ex(id) or held[id]
	end
end

local function new_in_backpack(): number?
	for _, id in ipairs(expected) do
		local before, now = held[id], Inventory.count_ex(id)
		if before and now and now > before then
			return id
		end
	end
	return nil
end

function Pets.check(): number?
	local messages = Chat.messages(KINDS)
	if messages == nil then
		return nil
	end
	local since = seen
	local newest = messages[#messages]
	seen = if newest then newest.uid else since or -1
	local got: number? = nil
	if since then
		for _, message in ipairs(messages) do
			if message.uid <= since then
				continue
			end
			if string.find(message.text, IN_BACKPACK, 1, true) then
				got = new_in_backpack() or expected[1]
			elseif string.find(message.text, FOLLOWING, 1, true) then
				got = expected[1]
			end
		end
	end
	if got then
		Log.log(NAME, `Got a pet: {Item.name(got) or got}`)
		Notify.drop(got, 1, true)
	end
	count_held()
	return got
end

function Pets.expect(...: number)
	Pets.check()
	expected, held = { ... }, {}
	count_held()
end

return Pets
