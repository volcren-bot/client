# Npcs

Finding and interacting with NPCs. An `Npc` has `index`, `id`, `name`, world `x`, `y`, scene `local_x`, `local_y`, `head_icons` and `dead`: true from the hit that empties its hitpoints bar, so while its death animation plays. `find` and `refresh` still return a dying NPC; `nearest` and any `Attack` pick skip it. Names match case-insensitively with colour tags stripped. NPCs that transform via a varbit or varp carry their base definition's name, often empty (e.g. Priestess Zul-Gwenwynig, id 2124): find those by id.

```luau
local Npcs = require("@volcren/npcs")
```

## Constants

Definition:

```luau
Npcs.PRAYER_ICONS = 440
Npcs.PRAYER_SPRITES = { [0] = "melee", [1] = "ranged", [2] = "magic" }
Npcs.SIGHT_TILES = 2
Npcs.SIGHT_TRIES = 3
Npcs.RESPONSE_MS = 3000
Npcs.RESPONSE_POLL_MS = 100
Npcs.RETRY_MS = { 600, 1500 }
Npcs.CANT_REACH = "i can't reach that"
Npcs.ANSWER_KINDS = { 0, 28, 114 }
```

- `PRAYER_ICONS`, `PRAYER_SPRITES`: the prayer head icon sprite archive (`headicons_prayer`) and the protection prayer each of its first sprites shows.
- `SIGHT_*`, `RESPONSE_*`, `RETRY_MS`, `CANT_REACH`, `ANSWER_KINDS` (the chat message kinds that count as an answer: game, NPC examine, dialogue): how `approach` uses an NPC you can't walk to.

Example:

```luau
print(Npcs.PRAYER_SPRITES[1])
```

## Npcs.overhead

Definition:

```luau
function Npcs.overhead(npc: Npc): string?
```

The protection prayer the NPC has up, `"melee"`, `"ranged"` or `"magic"`, from `npc.head_icons` (each `{ archive, sprite }`). Nil for none or another prayer icon. Re-read via `refresh` for NPCs that switch prayers.

Example:

```luau
for _, demon in Npcs.find("Tormented Demon") or {} do
	print(demon.index, Npcs.overhead(demon))
end
```

## Npcs.clean_name

Definition:

```luau
function Npcs.clean_name(name: string): string
```

`name` with tags like `<col=00ffff>` removed. `find` and `nearest` already compare this way.

Example:

```luau
print(Npcs.clean_name("<col=00ffff>Spirit pool</col>")) -- "Spirit pool"
```

## Npcs.distance

Definition:

```luau
function Npcs.distance(a: Tile, b: Tile): number
```

Chebyshev tile distance (diagonals count as one).

Example:

```luau
print(Npcs.distance({ x = 3200, y = 3200 }, { x = 3203, y = 3201 })) -- 3
```

## Npcs.options

Definition:

```luau
function Npcs.options(id: number): { string }?
```

The menu options an NPC type offers ("Talk-to", "Bank", "Collect"), read from the cache by `Host.npc_actions`. A type whose variable decides what it shows (charter crew, many bankers) gives the options of what it shows now. Empty when it shows nothing; nil when the cache can't be read.

Example:

```luau
print(table.concat(Npcs.options(3194) or {}, "/"))
```

## Npcs.find

Definition:

```luau
function Npcs.find(what: (string | number)?): { Npc }?
```

All loaded NPCs, or those matching a name or id. Nil when unreadable.

Example:

```luau
for _, npc in Npcs.find("Man") or {} do
	print(npc.name, npc.x, npc.y)
end
```

## Npcs.nearest

Definition:

```luau
function Npcs.nearest(what: (string | number)?, from: Tile): Npc?
```

The matching living NPC closest to `from`, or nil.

Example:

```luau
local npc = Npcs.nearest("Man", assert(Walker.position()))
```

## Npcs.nearest_with

Definition:

```luau
function Npcs.nearest_with(option: string, from: Tile, range: number?): Npc?
```

The NPC closest to `from`, at most `range` tiles away (default any), whose menu offers `option` (`Npcs.options`), or nil. It asks the nearest NPC first and stops at the first that offers it.

Example:

```luau
local trader = Npcs.nearest_with("Trade", assert(Walker.position()), 10)
```

## Npcs.refresh

Definition:

```luau
function Npcs.refresh(npc: Npc): Npc?
```

The current state of the NPC with the same `index`, or nil if gone.

Example:

```luau
local now = Npcs.refresh(npc)
```

## Npcs.model

Definition:

```luau
function Npcs.model(npc: Npc): NpcModel?
```

The NPC's model as drawn now, or nil.

Example:

```luau
local model = Npcs.model(npc)
```

## Npcs.clickbox

Definition:

```luau
function Npcs.clickbox(npc: Npc): Clickbox?
```

The on-screen [Clickbox](clickbox.md) of the NPC, or nil when not drawn.

The client draws only one of the 1×1 characters standing on a tile, but the mouse on that one lists the options of all of them. So `hover`, `click`, `interact` and `approach` aim at whoever is drawn on a hidden NPC's tile, you included, and click only what the menu says is this NPC's. This function still returns nil then, which tells whether the NPC itself is shown.

Example:

```luau
local box = Npcs.clickbox(npc)
if box then
	Clickbox.draw(box)
end
```

## Npcs.target

Definition:

```luau
function Npcs.target(npc: Npc): Point?
```

A human-like point to click on the NPC (`Clickbox.target`), or nil.

Example:

```luau
local point = Npcs.target(npc)
```

## Npcs.owns

Definition:

```luau
function Npcs.owns(npc: Npc, entry: MenuEntry): boolean
```

Whether a menu entry belongs to this exact NPC (by index, not name).

Example:

```luau
for _, entry in Host.menu() or {} do
	print(entry.option, Npcs.owns(npc, entry))
end
```

## Npcs.hovered

Definition:

```luau
function Npcs.hovered(npc: Npc): boolean
```

Whether the current menu lists this NPC, i.e. the mouse is on it.

Example:

```luau
print(Npcs.hovered(npc))
```

## Npcs.hover

Definition:

```luau
function Npcs.hover(npc: Npc): boolean
```

Moves the mouse onto the NPC, re-aiming as it moves, until the menu lists it. Turns and zooms the camera first if it's nearby but off screen.

Example:

```luau
Npcs.hover(npc)
```

## Npcs.hover_async

Definition:

```luau
function Npcs.hover_async(npc: Npc, at: Tile?): boolean
```

Queues the move as async input and returns at once, without turning the camera or checking the menu. Pass `at`, the tile you'll stand on when clicking, to aim at where the NPC will be drawn after a walk. False if there's nothing on screen to aim at.

Example:

```luau
Npcs.hover_async(npc)
```

## Npcs.click

Definition:

```luau
function Npcs.click(npc: Npc, button: Mouse.Button?, spam: number?): boolean
```

Hovers and clicks the NPC (left by default). `spam` is the chance of extra clicks, see [Interact.spam_click](interact.md#interactspam_click).

Example:

```luau
Npcs.click(npc)
```

## Npcs.interact

Definition:

```luau
function Npcs.interact(npc: Npc, option: string | { string }, walk_timeout_ms: (number | false)?, spam: number?): boolean
```

Picks `option` (or the first available of a list) on this NPC, retrying on a misclick and waiting for the walk it caused; `walk_timeout_ms` changes that wait and `false` skips it. `spam` as in `click`. For an `Attack` option it first switches hidden NPC 'Attack' options to left-click (`SettingsSide.show_npc_attack`), false when that fails or the NPC is dead or gone.

Example:

```luau
Npcs.interact(npc, "Talk-to")
```

## Npcs.projected

Definition:

```luau
function Npcs.projected(npc: Npc, at: Tile): Clickbox?
```

The NPC's tile cuboid (`Projection.cuboid`) as the camera would show it with the player on `at`, or nil.

Example:

```luau
local box = Npcs.projected(npc, { x = npc.x, y = npc.y })
```

## Npcs.reach

Definition:

```luau
function Npcs.reach(npc: Npc, size: number?): Host.ReachTarget
```

The NPC as a `Host.reach_route` target: its south-west tile and size (`SafeSpot.size` unless given).

Example:

```luau
local tiles = Host.reach_tiles(Npcs.reach(npc))
print(tiles and #tiles)
```

## Npcs.sight_tiles

Definition:

```luau
function Npcs.sight_tiles(npc: Npc, size: number?): { Tile }
```

The free tiles within `SIGHT_TILES` (2) of the NPC that see it, whatever stands between: a counter, a table, bars. Whether the NPC can be used from them is the server's choice per NPC, and nothing in the client says so. Empty when the scene can't be read.

Example:

```luau
print(#Npcs.sight_tiles(npc))
```

## Npcs.approach

Definition:

```luau
function Npcs.approach(npc: Npc, options: string | { string }, opts: Clickbox.Approach?): boolean
```

Walks towards the NPC and picks the first available of `options` once the pick would reach it, so an NPC behind a wall or fence is walked round to (see `Clickbox.approach`). Shows hidden NPC 'Attack' options first and refuses a dead NPC, as `interact` does.

**An NPC you can't walk to** (a bartender behind his counter) is used from the nearest of its `sight_tiles` you can walk to, unless the option is `Attack` or `stand` is given. Only the server knows if that works, so there it waits up to `RESPONSE_MS` for an answer even with `arrive_ms = false`: a new interface, the NPC turning to you, its dialogue or examine text, or a game message other than "I can't reach that". After `SIGHT_TRIES` (3) picks without one it raises an error, which ends the script rather than have it click forever.

Example:

```luau
Npcs.approach(npc, { "Talk-to", "Examine" })
```
