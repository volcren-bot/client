--!strict
local Host = require("@volcren/host")
local widget = Host.widget
local widget_children = Host.widget_children
type Widget = Host.Widget
local Chat = require("@volcren/chat")
local Interact = require("@volcren/interact")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")
local SidePanels = require("@volcren/side_panels")
local Widgets = require("@volcren/widgets")

local Music = {}

Music.GROUP = 239
Music.PLAYING = 4
Music.COUNT = 5
Music.VIEW = 9
Music.TRACKS = 11
Music.OPTION = "Play"
Music.LOCKED_COLOR = 0xff0000

Music.LOAD_TIMEOUT_MS = 3000
Music.PLAY_TIMEOUT_MS = 3000
Music.POLL_MS = 50
Music.NOTCH_PIXELS = 45
Music.MAX_NOTCHES = 6
Music.MAX_SCROLLS = 60

export type Track = { name: string, unlocked: boolean, area: Widget }

local function same(a: string, b: string): boolean
	return string.lower(a) == string.lower(b)
end

function Music.is_open(): boolean
	return SidePanels.is_open(SidePanels.MUSIC)
end

function Music.count(): (number?, number?)
	local w = widget(Music.GROUP, Music.COUNT)
	local unlocked, total = string.match(w and w.text or "", "(%d+)%s*/%s*(%d+)")
	return tonumber(unlocked), tonumber(total)
end

function Music.tracks(): { Track }
	local tracks: { Track } = {}
	for _, w in ipairs(widget_children(Music.GROUP, Music.TRACKS) or {}) do
		local name = Chat.clean(w.text or "")
		if name ~= "" then
			table.insert(tracks, { name = name, unlocked = w.text_color ~= Music.LOCKED_COLOR, area = w })
		end
	end
	return tracks
end

local function is_loaded(): boolean
	local wanted = Music.count()
	if wanted == nil then
		return false
	end
	local unlocked = 0
	for _, track in ipairs(Music.tracks()) do
		if track.unlocked then
			unlocked += 1
		end
	end
	return unlocked == wanted
end

function Music.open(): boolean
	return SidePanels.open(SidePanels.MUSIC) and Widgets.wait_for(is_loaded, Music.LOAD_TIMEOUT_MS, Music.POLL_MS)
end

function Music.find(name: string): Track?
	for _, track in ipairs(Music.tracks()) do
		if same(track.name, name) then
			return track
		end
	end
	return nil
end

function Music.is_unlocked(name: string): boolean?
	if not is_loaded() then
		return nil
	end
	local track = Music.find(name)
	return if track then track.unlocked else nil
end

function Music.playing(): string?
	local w = widget(Music.GROUP, Music.PLAYING)
	local name = Chat.clean(w and w.text or "")
	return if name ~= "" then name else nil
end

function Music.is_playing(name: string): boolean
	local playing = Music.playing()
	return playing ~= nil and same(playing, name)
end

function Music.scroll_to(name: string): Track?
	for _ = 1, Music.MAX_SCROLLS do
		local track, view = Music.find(name), widget(Music.GROUP, Music.VIEW)
		if track == nil or view == nil or not Music.is_open() then
			return nil
		end
		local above = view.y - track.area.y
		local below = track.area.y + track.area.height - (view.y + view.height)
		if above <= 0 and below <= 0 then
			return track
		end
		local notches = math.ceil(math.max(above, below) / Music.NOTCH_PIXELS)
		Mouse.scroll(math.clamp(notches, 1, Music.MAX_NOTCHES), below > 0, view)
		Random.sleep(150, 300)
	end
	return nil
end

function Music.play(name: string): (boolean, string?)
	if Music.is_playing(name) then
		return true, nil
	end
	if not Music.open() then
		return false, "the music tab didn't open"
	end
	local track = Music.find(name)
	if track == nil then
		return false, `there is no track called {name}`
	end
	if not track.unlocked then
		return false, `{track.name} isn't unlocked`
	end
	local shown = Music.scroll_to(name)
	if shown == nil then
		return false, `couldn't scroll to {track.name}`
	end
	if not Interact.with(shown.area, Music.OPTION) then
		return false, `couldn't click {track.name}`
	end
	local started = Widgets.wait_for(function(): boolean
		return Music.is_playing(name)
	end, Music.PLAY_TIMEOUT_MS, Music.POLL_MS)
	return started, if started then nil else `{track.name} didn't start`
end

return Music
