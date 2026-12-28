# Walker

Walking around: finding where you are, planning a route and clicking tiles on screen.

```luau
local Walker = require("@volcren/walker")
```

## Walker.position

Definition:
```luau
function Walker.position(): { x: number, y: number, plane: number? }?
```
Your current tile and plane, or `nil` when not logged in.

Example:
```luau
local Walker = require("@volcren/walker")

local me = Walker.position()
print(if me then `at {me.x}, {me.y}` else "unavailable")
```

## Walker.relative

Definition:
```luau
function Walker.relative(dx: number, dy: number): Tile?
```
The tile `dx` east and `dy` north of you (negative for west and south).

Example:
```luau
local Walker = require("@volcren/walker")

local target = Walker.relative(0, 5)
print(target and target.x, target and target.y)
```

## Walker.path

Definition:
```luau
function Walker.path(to: Tile, from: Tile?): { Tile }?
```
A walking path from you (or `from`) to `to` (`Host.find_path`), both ends included.

Example:
```luau
local Walker = require("@volcren/walker")

local goal = assert(Walker.relative(8, 8))
local path = Walker.path(goal)
print(if path then `{#path} steps` else "unavailable")
```

## Walker.route

Definition:
```luau
function Walker.route(to: Tile, from: Tile?): (Host.SceneRoute?, string?)
```
The route the game walks if you click `to`, from you (or `from`), every tile with you first. It uses the loaded scene, so it works in instances and knows opened doors. `reached` is `false` when `to` can't be reached; the route then ends where the game would stop. No route at all gives `nil` and the reason, which can be a failed read of the scene, so don't take `nil` for unreachable.

Example:
```luau
local Walker = require("@volcren/walker")

local goal = assert(Walker.relative(6, -3))
local route, why = Walker.route(goal)
if route then
	print(`{#route.tiles - 1} steps`, if route.reached then "" else "(ends short of it)")
else
	print(`no route: {why}`)
end
```

## Walker.show_route

Definition:
```luau
function Walker.show_route()
```
While `Host.script_debugging()` is on, draws `Walker.route` from you to the tile of the last walk click: path tiles yellow, tiles a run jumps over faded, the end green (or red when the route stops short). The route is taken once, when the walker clicks, and stays fixed (tiles and which ones are faded) while you walk it; later calls only drop the tiles up to where you stand (the drawing follows the camera by itself), and a new destination takes a new one. Walker calls it after each click and on every step of its waits, and `Walker.walk` and `Walker.wait_arrival` clear the drawing when they return; with debugging off or no walk flag it clears what it drew. It draws as the `walker route` layer of [DebugDraw](debug_draw.md), so a script's own debug layers stay on screen with it. Call it from your own wait loops to keep trimming the walked tiles.

Example:
```luau
local Host = require("@volcren/host")
local Walker = require("@volcren/walker")

Walker.click_tile(assert(Walker.relative(5, 2)))
for _ = 1, 20 do
	Walker.show_route()
	Host.sleep(100)
end
```

## Walker.follow_destination

Definition:
```luau
function Walker.follow_destination()
```
Forgets the walker's own last click and its frozen route, so the next `Walker.show_route` draws the route to the game's walk flag instead. `Clickbox.interact` calls it before clicking a thing, so the route the game takes to an object, NPC or item shows too.

Example:
```luau
local Walker = require("@volcren/walker")

Walker.follow_destination()
```

## Walker.hide_route

Definition:
```luau
function Walker.hide_route()
```
Clears what `Walker.show_route` drew, if anything. Call it when your own walk loop ends.

Example:
```luau
local Walker = require("@volcren/walker")

Walker.hide_route()
```

## Walker.click_tile

Definition:
```luau
function Walker.click_tile(tile: Tile): boolean
```
Clicks a tile so you walk there. It turns the camera to show the tile (`Camera.face`) and zooms out in up to two steps if it's still hidden, then tracks a spot inside one of the tile's triangles ([Track](track.md)) and clicks once "Walk here" is offered. A mouse already on the tile stays in its triangle, so a pre-hover is clicked where it is; when something covers that spot, it tries the other triangle before the right-click menu. The client sometimes resolves "Walk here" to another tile than the one under the mouse, even a blocked one, so the entry's tile must be this one. When neither triangle offers it, or the walk's destination (checked for `Walker.CLICK_CHECK_MS`, 700) is another tile because something covers it, it turns the camera `TURN_MIN_DEGREES`..`TURN_MAX_DEGREES` (15..40) either way and tries the tile again, up to `MINIMAP_AFTER` (3) times, and only then clicks it on the minimap; a different angle usually uncovers the tile. A tile an NPC stands on is never left-clicked, even with "Walk here" on top: the NPC's model can move under the mouse between the menu read and the press, so it takes "Walk here" from the right-click menu. NPCs without a name are left out, since they have no menu options to take the click; minigames use them as invisible markers on walkable tiles. It never clicks a neighbouring tile instead, since callers want this exact one. `false` when the tile can't be clicked on screen, or when the game acted on another option (the tile slid under an object between the check and the click); `true` once a walk was clicked, even if it still goes elsewhere.

Example:
```luau
local Walker = require("@volcren/walker")

local ok = Walker.click_tile(assert(Walker.relative(2, 0)))
print(ok)
```

## Walker.tap_tile

Definition:
```luau
function Walker.tap_tile(tile: Tile): boolean
```
Clicks "Walk here" on a tile once, where it's shown now: no camera turn or zoom, no right-click menu, and no wait for the walk to start. It's for loops that act every game tick and check the walk themselves, where [Walker.click_tile](#walkerclick_tile)'s camera turns and its wait for the destination (up to `CLICK_CHECK_MS`) would cost ticks. It aims near the tile's centre ([Track.central_spot](track.md#trackcentral_spot)), so a tile sliding while the camera follows the character is still under the mouse at the press. `false` when the tile is off screen, behind a panel, offers no "Walk here" for this tile, has an NPC on it, or the game acted on another option.

Example:
```luau
local Walker = require("@volcren/walker")

local ok = Walker.tap_tile(assert(Walker.relative(0, 2)))
print(ok)
```

## Walker.tap_tile_on

Definition:
```luau
function Walker.tap_tile_on(tile: Tile, ready: () -> boolean?, timeout_ms: number?): boolean
```
Like [Walker.tap_tile](#walkertap_tile), but keeps the mouse on the tile while it slides ([Track.follow](track.md#trackfollow)) and clicks only once `ready()` is true, such as on the tick you reach the tile before it. Right after you stop, the camera is still catching up, so a tile shown then is moving and a plain tap needs a few mouse moves (400-600 ms) to catch it; following it from before then clicks within about one frame of `ready`. `ready` runs on every poll until it says true (see [Track.follow](track.md#trackfollow)), so a loop can keep the mouse on the tile it expects to click next while it waits for the next tick, decide there, and return nil to drop the click when the new tick changes its mind. Gives up after `timeout_ms` (default `Walker.ARRIVAL_TAP_MS`, 1800) without clicking. Same `false` cases as `tap_tile`, plus losing the tile, the timeout, or `ready` returning nil.

Example:
```luau
local Host = require("@volcren/host")
local Walker = require("@volcren/walker")

local stop = assert(Walker.relative(4, 0))
Walker.tap_tile(stop)
local ok = Walker.tap_tile_on(assert(Walker.relative(4, 3)), function()
	local me = Host.server_tile()
	return me ~= nil and me.x == stop.x and me.y == stop.y
end)
print(ok)
```

## Walker.hover_tile_async

Definition:
```luau
function Walker.hover_tile_async(tile: Tile, at: Tile?): boolean
```
Starts moving the mouse over a tile and returns at once; no camera turn, no click. Pass `at`, the tile you'll stand on when clicking, to aim where the tile will show then. `false` when the tile is off screen or behind a panel. Any other input stops the move.

Example:
```luau
local Walker = require("@volcren/walker")

Walker.click_tile(assert(Walker.relative(4, 0)))
local there = assert(Walker.relative(4, 0))
Walker.hover_tile_async(assert(Walker.relative(8, 0)), there)
```

## Walker.wait_arrival

Definition:
```luau
function Walker.wait_arrival(tile: Tile, timeout_ms: number?): boolean
```
Waits until you stand on the tile. `false` after `timeout_ms` (default 10000) or when logged out.

Example:
```luau
local Walker = require("@volcren/walker")

local goal = assert(Walker.relative(2, 0))
Walker.click_tile(goal)
print("arrived:", Walker.wait_arrival(goal, 8000))
```

## Walker.walk_tile

Definition:
```luau
function Walker.walk_tile(tile: Tile, timeout_ms: number?): boolean
```
`click_tile` then `wait_arrival`.

Example:
```luau
local Walker = require("@volcren/walker")

local ok = Walker.walk_tile(assert(Walker.relative(3, 0)))
print(if ok then "arrived" else `didn't arrive`)
```

## Walker.distance

Definition:
```luau
function Walker.distance(a: Tile, b: Tile): number
```
Chebyshev distance: the larger of the x and y gaps, which is the number of steps.

Example:
```luau
local Walker = require("@volcren/walker")

print(Walker.distance({ x = 3200, y = 3200 }, { x = 3203, y = 3210 })) -- 10
```

## Walker.on_minimap

Definition:
```luau
function Walker.on_minimap(tile: Tile): boolean
```
Whether a tile is within `Walker.MINIMAP_REACH` (0.8) of the minimap's radius, clear of the orbs and compass.

Example:
```luau
local Walker = require("@volcren/walker")

print(Walker.on_minimap(assert(Walker.relative(10, 0))))
```

## Walker.click_minimap

Definition:
```luau
function Walker.click_minimap(tile: Tile): boolean
```
Clicks a tile on the minimap and waits up to 1.2 s for a destination. The server paths, so it works in instances. A minimap zoom below `Walker.MINIMAP_ZOOM_MIN` (4) is first raised to it, or with `MINIMAP_ZOOM_HIGHER_CHANCE` to a random higher level. `false` when the zoom can't be set, the tile isn't on the minimap, or no destination appears.

Example:
```luau
local Walker = require("@volcren/walker")

local ok = Walker.click_minimap(assert(Walker.relative(0, 12)))
print(ok)
```

## Walker.walk

Definition:
```luau
function Walker.walk(to: Tile, options: WalkOptions?): boolean
```
Walks to a tile on any plane, using transports, doors, ladders, stairs and agility shortcuts. Returns `false` when it times out, is stopped, can't plan, or stops getting closer. `Walker.DEBUG = true` logs each step.

**A goal with no way raises `no way from ... to ...`** (stopping the script unless caught with `pcall`): before moving, it takes usable transports (`Transports.travel`, up to `Walker.TRANSPORT_HOPS`), then asks `Transports.walkable`, and tries `climb_toward` once when the goal is on another plane (up only within `CLIMB_UP_RANGE` tiles of the goal: a ladder far away leads to some other building's upper floor). With `transports = false` or `straight` it skips all that and returns `false` instead.

**A walk from safety into the Wilderness raises `won't walk ... into the Wilderness`** unless `options.wilderness` (default `Transports.WILDERNESS`, false) is on. Transports are tried first, so a trip that lands inside, like a ring of dueling to Ferox Enclave, still works; only the walk is refused. Scripts that fight or travel in the Wilderness turn it on for those walks.

**Transports are chosen when a walk starts, and again in the Wilderness.** Most teleports work only up to level 20 and some up to 30 (`Walker.WILDERNESS_TELEPORT_LEVELS`), so a walk that starts deeper stops once it crosses down to one of those levels and asks `Transports.travel` again. Without that, a walk out of level 23 that started on foot stayed on foot all the way to Ferox Enclave, past where a ring of dueling would have taken it.

How it walks (all tunable via the `Walker.*` constants in the source):
- **Zoom and pitch.** Before anything else, a zoom or pitch outside its antiban range is brought inside it ([`Tasks.apply_zoom_range`, `Tasks.apply_pitch_range`](antiban_tasks.md)).
- **Planning.** `Host.nav_plan` over the loaded scene's planes and the cache beyond, without the doors of quests in progress (`Walker.QUEST_AVOID`, see `Walker.plan`); replans after a door or climb, a scene load, more than `OFF_PATH` tiles off the plan, and every `REPLAN_MS`.
- **Clicking.** A plan tile an NPC stands on is passed over for a nearer one, or picked from the right-click menu when none is left. The farthest plan tile on screen (`SCREEN_PADDING` inside the view, within `SCREEN_REACH`, inside the loaded scene by `SCENE_MARGIN`). A tile whose "Walk here" leads to another tile, because a model in front of it (scenery, an NPC) catches the mouse and the client walks to the model's tile, is clicked anyway when that tile is a plan tile or one the nearby tiles below would take, isn't within `SETTLE_TILES` of you while you move, and has no NPC on it; otherwise nearer plan tiles are tried. When no plan tile is on screen or none takes the click, it tries on-screen tiles touching the path, farthest along first, that the game's route reaches in at most `NEARBY_DETOUR` (2) more steps than the path. A failed click there is a miss, and so is a pass with nothing to click, which turns the camera toward the path (or `TURN_MIN_DEGREES`..`TURN_MAX_DEGREES` when it already faces it). Only after `MINIMAP_AFTER` (3) misses in a row does it click the minimap; any click resets the count. The next click goes in with `CLICK_AHEAD_MIN_MS`..`CLICK_AHEAD_MAX_MS` of walking left, timed from the server tile, aiming where the tile will be when the mouse arrives. With `npc_blocks` in the plan, a tile is clicked only if the game's route to it from the server tile neither steps onto one nor cuts its corner, since the server paths clicks without them and stops at the NPC. The same goes for stepping onto a tile in `avoided`. The game keeps the walk flag when the server stops you short, so a flag is ignored once you have neither moved nor clicked for `FLAG_STALE_MS`; trusting it left the walker waiting forever beside an NPC that a plan made before it loaded had walked into.
- **Camera.** Faces the camera target: the average of the next `STEER_TILES` plan tiles from the tile you stand on (stopping at `SCREEN_REACH`, the plane or the scene's edge), give or take `STEER_NOISE_DEGREES`, once the camera is more than `STEER_MIN_DEGREES` off it; before setting off, after clicks and every `STEER_CHECK_MS`, and at any angle when no tile could be clicked. It is judged from where you stand, not from the click: judging the route past the click by its furthest visible tile swung the camera to whichever side the next bend fell. Raises a pitch lower than `LOW_PITCH` below max.
- **Fidgets.** While waiting for the flag, random small yaw, pitch, zoom or mouse moves (`FIDGET_*`), with a chance that drops each roll. Zoom fidgets stay inside the script's `Antiban.set_zoom_range`.
- **Doors and climbs.** Clicked once within `ACTION_RANGE` and on screen. A door is done when the plan no longer goes through it; a "seems to be stuck" door (`DOOR_STUCK`) is planned round. A climb is done when the plane changes (a shortcut: near its landing tile). Pauses `CLIMB_PAUSE_MIN_MS`..`CLIMB_PAUSE_MAX_MS` after a plane change, `SHORTCUT_PAUSE_MS` after a same-plane obstacle. One idle for `ACTION_IDLE_MS` is retried `ACTION_ATTEMPTS` times, then avoided.
- **Wrong plane.** If the walk ends off the goal's plane, `climb_toward` (same limit going up) and walk again, up to `CLIMB_TRIES`.
- **Debug drawing.** While `Host.script_debugging()` is on, besides `show_route` it draws the `walker camera` layer: the camera target's tile labelled "Camera target" (`CAMERA_TARGET_COLOR`) with a line to it from your tile (`CAMERA_LINE_COLOR`), and every tile this walk clicked labelled "Step N" in click order (`STEP_COLOR`). The target is worked out on every step, so the line follows you between turns. The layer is cleared when the walk returns.

`options`:
- `near`: done within this many tiles on `plane` (default 2).
- `timeout_ms`: default `Walker.TIMEOUT_MS` (90000), extended by `WALK_MS_PER_TILE` per planned tile.
- `on_step(tile)`: called about every 50 ms, also on the walk to a transport's start; `false` stops.
- `straight`: click the straight line on your plane and let the server path.
- `randomize`: per-walk noise on tile costs, sometimes clicking short (`SHORTER_CHANCE`, `SHORTER_MAX`) (default true).
- `before_click(target, here, step)`: called before each click; `false` stops. `step` is the route the game walks for a click on `target` (`Walker.route`, you first), so `#step - 1` is how many tiles the step covers round any bends; empty before a door, climb or shortcut.
- `after_click(target, here, step)`: called once a walk click lands, with the tile actually clicked (a fallback can pick a nearer one than `before_click` saw) and its `step`.
- `accept(entry)`: another menu entry a tile click may take besides "Walk here".
- `plane`: the goal's plane (default yours at the start).
- `doors`, `climbs`, `shortcuts`: allow each (default true). Shortcuts are those your Agility level allows outside the Wilderness that save `Transports.SHORTCUT_MIN_SAVING_TILES`; needed gear in the inventory is equipped and left on.
- `transports`: `false` to walk only, or `{ exclude, min_saving_ticks }` for `Transports.travel`.
- `wilderness`: allow a walk from safety into the Wilderness, and pass it on to `Transports.travel` (default `Transports.WILDERNESS`).
- `prefer_house`: go through the player's house instead of a regular trip that lands near where the house can take you (`Transports.choose`'s `prefer_house`). Default `Walker.PREFER_HOUSE` (false).
- `run`: `false` leaves run as it is. Otherwise run is turned on while walking when it is off with more than `RUN_ABOVE_ENERGY` (30) percent energy; when that fails, as when the game forbids running for a while, it is tried again after `RUN_RETRY_MS`.
- `nav`: extra `Host.NavOptions`.

Example:
```luau
local Walker = require("@volcren/walker")
local Player = require("@volcren/player")

local ok = Walker.walk({ x = 3164, y = 3486 }, {
	near = 3,
	plane = 0,
	on_step = function(tile)
		return (Player.hitpoints() or 99) > 10
	end,
})
print(ok)
```

## Walker.here

Definition:
```luau
function Walker.here(): NavTile?
```
Your tile with its plane.

Example:
```luau
local Walker = require("@volcren/walker")

local me = Walker.here()
print(me and `{me.x}, {me.y} on plane {me.plane}`)
```

## Walker.plan

Definition:
```luau
function Walker.plan(to: Tile, plane: number?, options: Host.NavOptions?): NavPlan?
```
`Host.nav_plan` from you to `to` on `plane` (default yours); `nil` and a log line when there is none.

**Quest doors are left shut.** `Walker.QUEST_AVOID` maps a quest-list name to doors added to `avoid` while `Quests.state` says the quest is `started`, here and in `Walker.walk`: the Lumbridge castle kitchen's doors during Recipe for Disaster. A door is matched by id and tile, so a door the quest swaps for another object id needs that id listed too. Beyond the loaded scene the plan uses cache collision with doors open, so a far plan may still cross the kitchen until it loads and the walk replans.

Example:
```luau
local Walker = require("@volcren/walker")

local plan = Walker.plan({ x = 3208, y = 3220 }, 2)
for _, action in ipairs(plan and plan.actions or {}) do
	print(action.kind, action.loc.option, action.loc.x, action.loc.y)
end
```

## Walker.plain_walk

Definition:
```luau
function Walker.plain_walk(to: Tile, near: number?): boolean
```
Whether `walk`'s plan to within `near` of `to` needs no door, climb or shortcut, so one click on the target walks all the way. False mid-crossing on stepping stones, or when the shortest way uses a shortcut.

Example:
```luau
local Walker = require("@volcren/walker")

print(Walker.plain_walk({ x = 1621, y = 4016 }, 3))
```

## Walker.last_click

Definition:
```luau
function Walker.last_click(): Tile?
```
Where you are walking: the last tile clicked, or the client's destination when that is more than 2 tiles from it (a walk not started here). `nil` when there's no destination.

Example:
```luau
local Walker = require("@volcren/walker")

local target = Walker.last_click()
if target then
	print("walking to", target.x, target.y)
end
```

## Walker.ahead

Definition:
```luau
Walker.WALK_MS_PER_TILE = 600
Walker.RUN_MS_PER_TILE = 300

function Walker.ahead(ms: number): Host.FinePoint?
```
How far in fine units you'll have moved `ms` from now, along the game's route to the flag (or the server path's end once the flag clears), at run or walk speed. Zero when standing. Pass it to `Projection.shifted` to see where things will be on screen.

Example:
```luau
local Walker = require("@volcren/walker")

local shift = Walker.ahead(400)
if shift then
	print(`in 400 ms the player is {shift.x}, {shift.y} fine units from here`)
end
```

## Walker.on_screen

Definition:
```luau
function Walker.on_screen(tile: Tile): boolean
```
Whether the tile is fully inside the game view, `Walker.SCREEN_PADDING` from its edges and clear of interface panels.

Example:
```luau
local Walker = require("@volcren/walker")

print(Walker.on_screen(assert(Walker.relative(3, 0))))
```

## Walker.climb_toward

Definition:
```luau
Walker.CLIMB_REACH = 10
Walker.CLIMB_UP_RANGE = 32
Walker.CLIMB_TRIES = 2
Walker.CLIMB_TIMEOUT_MS = 6000
function Walker.climb_toward(plane: number): boolean
```
One plane toward `plane` without a plan: uses the nearest object within `CLIMB_REACH` offering `Climb-down` (or `Climb-up`), matched ignoring case and treating a hyphen as a space, since some ladders spell it `Climb Down`, and waits up to `CLIMB_TIMEOUT_MS` for the plane to change. `false` when already there, no such object, or no change.

Example:
```luau
local Walker = require("@volcren/walker")

print(Walker.climb_toward(0))
```

## Walker.guard_on

Definition:
```luau
function Walker.guard_on(plan: NavPlan): (number?, string?)
```
The index of the first tile in `plan` whose next step walks past a guard who hasn't let you in yet, or 1 when the plan starts behind one, and the guard's row menu (`Transports.locked_guard`). `Walker.walk` stops on that tile and talks to the guard before going on, and `Walker.plain_walk` is false for a plan with one.

Example:
```luau
local Walker = require("@volcren/walker")

local plan = Walker.plan({ x = 2482, y = 2885 })
print(if plan then Walker.guard_on(plan) else nil)
```
