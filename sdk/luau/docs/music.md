# Music

The music tab: which track plays, which are unlocked, and playing one. Track names match in any case.

The game only colours the track list once the tab has been opened, so whether a track is unlocked can't be read before `Music.open`.

```luau
local Music = require("@volcren/music")
```

## Constants

Definition:
```luau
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
```
The tab's interface group and components, the menu option and text colour of its tracks, and the timeouts and scroll steps.

## Music.is_open

Definition:
```luau
function Music.is_open(): boolean
```
Whether the music tab is the open side panel.

Example:
```luau
print(Music.is_open())
```

## Music.open

Definition:
```luau
function Music.open(): boolean
```
Opens the music tab and waits until as many tracks show as unlocked as the tab's counter says. False when either doesn't happen.

Example:
```luau
if not Music.open() then
	print("the music tab didn't open")
end
```

## Music.count

Definition:
```luau
function Music.count(): (number?, number?)
```
How many tracks are unlocked and how many there are; nil when the counter can't be read.

Example:
```luau
local unlocked, total = Music.count()
print(unlocked, total)
```

## Music.tracks

Definition:
```luau
type Track = { name: string, unlocked: boolean, area: Widget }

function Music.tracks(): { Track }
```
Every track in the list. `unlocked` is only right once `Music.open` has succeeded; `area` can be scrolled out of view.

Example:
```luau
if Music.open() then
	for _, track in ipairs(Music.tracks()) do
		if not track.unlocked then
			print(track.name)
		end
	end
end
```

## Music.find

Definition:
```luau
function Music.find(name: string): Track?
```
The track with this name, or nil.

Example:
```luau
print(Music.find("Al Kharid") ~= nil)
```

## Music.is_unlocked

Definition:
```luau
function Music.is_unlocked(name: string): boolean?
```
Whether the track is unlocked. Nil when no track has this name or the list isn't coloured yet: call `Music.open` first.

Example:
```luau
if Music.open() then
	print(Music.is_unlocked("Oh Rats!"))
end
```

## Music.playing

Definition:
```luau
function Music.playing(): string?
```
The name of the track the tab shows as playing, or nil.

Example:
```luau
print(Music.playing())
```

## Music.is_playing

Definition:
```luau
function Music.is_playing(name: string): boolean
```
Whether this track is the one playing.

Example:
```luau
print(Music.is_playing("Al Kharid"))
```

## Music.scroll_to

Definition:
```luau
function Music.scroll_to(name: string): Track?
```
Scrolls the open list until the track is fully in view and returns it. Nil when there is no such track, the tab isn't open or a scroll doesn't move the list.

Example:
```luau
if Music.open() then
	Music.scroll_to("Zealot")
end
```

## Music.play

Definition:
```luau
function Music.play(name: string): (boolean, string?)
```
Plays a track and waits until the tab shows it as playing; does nothing when it already is. On failure the second value says why, such as a track that isn't unlocked.

Example:
```luau
local ok, why = Music.play("Al Kharid")
if not ok then
	print(why)
end
```
