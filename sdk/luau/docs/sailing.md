# Sailing

The player's sailing state, and sailing their boat: taking the helm, the sail controls, heading and routed trips across the sea.

```luau
local Sailing = require("@volcren/sailing")
```

Being aboard is varbit 19104 (`sailing_player_is_on_player_boat`). Aboard, the player's position is a tile of the boat's own map (x above 14000, plane 1, placed anew each time they board), not the sea's. The dock's objects, its gangplank included, are among `Objects` with `view` 0 and tiles of the sea's map, so pick them by name or id rather than by distance from the player. Disembark is on the gangplank of the berth the boat is moored at; another berth's answers "I can't do that from here!".

Steering is varbit 19205 (`sailing_sidepanel_player_at_helm`): "Navigate" on the boat's Helm sets it to 1 and "Stop-navigating" back to 0, whether the sailing panel is shown or not. The same clicks also change varbit 19105 (`sailing_boat_facility_lockedin`, 3 at the helm, 0 free), which names the facility the player is locked into.

The boat's move mode is varbit 19175 (`sailing_sidepanel_boat_move_mode`): 0 stopped, 2 sailing, 3 reversing, and 4 after boarding or relogging until the first order. The sailing panel's Facilities section shows the controls for the mode: "Set sails", "Reverse" and "Set sails" when stopped, "Un-set sails", "Lower speed" and "Raise speed" when sailing, and "Stop boat", "Reverse" and "Stop boat" when reversing. Speed changes no varbit. Un-setting the sails drifts the boat 3 to 6 tiles before it rests.

While sailing, gusts of wind come: varbit 19110 (`sailing_boat_time_till_trim`) counts down to the next, then varbit 19111 (`sailing_boat_time_trim_window`) counts down the gust, about 8 seconds, while "Trim" on the boat's Sails gives Sailing XP and a burst of speed (varbit 19112, `sailing_boat_speedboost_duration`). The helmsman can trim without leaving the helm.

At the helm, the sea gives a "Set heading" entry whose tile is the one under the cursor. The boat turns toward it in place or under way, but not while blocked, as at a berth. A heading is 0 to 2047, snapped by the game to 16 directions: 0 faces south, 512 west, 1024 north and 1536 east. The hull reaches well ahead of the boat's position (7 tiles for a sloop, 3 behind), which is why routes keep the whole hull clear rather than the boat's tile.

## Constants

Definition:
```luau
Sailing.ABOARD_VARBIT = Camera.ABOARD_VARBIT
Sailing.AT_HELM_VARBIT = 19205
Sailing.MODE_VARBIT = 19175
Sailing.TRIM_WINDOW_VARBIT = 19111
Sailing.SPEED_BOOST_VARBIT = 19112
Sailing.STOPPED = 0
Sailing.SLOW = 1
Sailing.SAILING = 2
Sailing.REVERSING = 3
Sailing.HELM = "Helm"
Sailing.SAILS = "Sails"
Sailing.TRIM = "Trim"
Sailing.NAVIGATE = "Navigate"
Sailing.SET_HEADING = "Set heading"
Sailing.CANCEL = "Cancel"
Sailing.SET_SAILS = "Set sails"
Sailing.UNSET_SAILS = "Un-set sails"
Sailing.STOP_BOAT = "Stop boat"
Sailing.REVERSE = "Reverse"
Sailing.RAISE_SPEED = "Raise speed"
Sailing.LOWER_SPEED = "Lower speed"
Sailing.LEADS_TO = { [SET_SAILS] = SAILING, [UNSET_SAILS] = STOPPED, [STOP_BOAT] = STOPPED, [REVERSE] = REVERSING, [RAISE_SPEED] = SAILING, [LOWER_SPEED] = SLOW }
Sailing.HEADINGS = 2048
Sailing.DIRECTIONS = 16
Sailing.TILE = 128
Sailing.AIM_TILES = { 24, 20, 16, 13, 10, 8, 6, 4, 2, 1 }
Sailing.AIM_JITTER = 2
Sailing.AIM_MARGIN = 0.7
Sailing.AIM_SIDES = { 0, 1, -1, 2, -2 }
Sailing.AIM_CLEAR_TILES = 6
Sailing.AIM_ZOOM = 300
Sailing.ZOOM_PERCENT = { 0, 15 }
Sailing.FACE_MS = { 2500, 6000 }
Sailing.ARRIVE = 3
Sailing.LOOKAHEAD = 6
Sailing.DRIFT_TILES = { 2, 4 }
Sailing.REJOIN_TILES = 1
Sailing.TICK_MS = 600
Sailing.REACTION_MS = 600
Sailing.FULL_SPEED = 4
Sailing.SLOW_SPEED = 1.6
Sailing.SLOW_GOAL_TILES = 10
Sailing.BRAKE_TILES = 4
Sailing.MAX_LEAD_TILES = 24
Sailing.TURN_BACK = 6
Sailing.SEGMENTS_AHEAD = 8
Sailing.COAST_S = 1.1
Sailing.OVERSHOOT_TILES = 2
Sailing.STUCK_MS = 3600
Sailing.STUCK_TILES = 0.5
Sailing.BERTH_TILES = 3
Sailing.LEAVE_MS = 30000
Sailing.REVERSE_MS = 2400
Sailing.BLOCKED_MS = 1800
Sailing.BACK_TILES = 12
Sailing.CLEAR_LEG_TILES = 2
Sailing.HULL_STEP = 0.5
Sailing.HULL_SLACK = 0.1
Sailing.SAIL_TIMEOUT_MS = 600000
Sailing.WAIT_MS = 2400
Sailing.HELM_MS = 6000
Sailing.POLL_MS = 120
Sailing.ATTEMPTS = 3
Sailing.TRIM_REACTION_MS = { 300, 1800 }
Sailing.SHARK_TILES = 6
Sailing.KRAKEN_SENSE = 10
Sailing.KRAKEN_RANGE = 12
Sailing.ATTACK_TARGET_TILES = 4
Sailing.ATTACK_SOURCE_TILES = 2
Sailing.AGGRO_MS = 8000
export type Hostile = { hit: number, sense: number, range: number }
Sailing.HOSTILE = {
	["Hammerhead shark"] = { hit = 7, sense = SHARK_TILES, range = SHARK_TILES },
	["Tiger shark"] = { hit = 9, sense = SHARK_TILES, range = SHARK_TILES },
	["Pygmy kraken"] = { hit = 10, sense = KRAKEN_SENSE, range = KRAKEN_RANGE },
	["Spined kraken"] = { hit = 14, sense = KRAKEN_SENSE, range = KRAKEN_RANGE },
	["Great white shark"] = { hit = 15, sense = SHARK_TILES, range = SHARK_TILES },
	["Armoured kraken"] = { hit = 18, sense = KRAKEN_SENSE, range = KRAKEN_RANGE },
	["Veiled kraken"] = { hit = 19, sense = KRAKEN_SENSE, range = KRAKEN_RANGE },
	["Vampyre kraken"] = { hit = 22, sense = KRAKEN_SENSE, range = KRAKEN_RANGE },
}
Sailing.BOAT_VARBIT = 18554
Sailing.KEEL_VARBIT = 19266
Sailing.SLOT_STRIDE = 38
Sailing.KEEL_ARMOUR = { 1, 2, 3, 4, 6, 8, 10 }
Sailing.SHOW_LAYER = "sailing"
Sailing.SHOW_TILES = 48
Sailing.ROUTE_COLOR = Draw.CYAN
Sailing.STEER_COLOR = Draw.MAGENTA
Sailing.HOSTILE_COLOR = Draw.RED
Sailing.HARMLESS_COLOR = Draw.GREEN
Sailing.HAZARD_COLOR = Draw.color(255, 140, 0)
Sailing.POOL_COLOR = Draw.YELLOW
Sailing.LEARNED_COLOR = Draw.color(190, 90, 255)
Sailing.EXPOSED_SLOW = 2
Sailing.HUNTED_SLOW = 4
Sailing.SENSED_SLOW = 6
Sailing.STORM_RESIST_VARBIT = 19248
Sailing.RAPIDS_RESIST_VARBIT = 19249
Sailing.FETID_RESIST_VARBIT = 19252
Sailing.CRYSTAL_RESIST_VARBIT = 19253
Sailing.ICY_RESIST_VARBIT = 19255
Sailing.HAZARDS = {
	{ name = "stormy seas", ids = 60426..60430, radius = 12, resist = STORM_RESIST_VARBIT, need = 1, upgrade = "an oak mast and linen sails or better" },
	{ name = "fetid waters", ids = 60356..60358, radius = 4, resist = FETID_RESIST_VARBIT, need = 1, upgrade = "an Innoculation station" },
	{ name = "crystal-flecked waters", ids = 60415..60423, radius = 3, resist = CRYSTAL_RESIST_VARBIT, need = 1, upgrade = "an adamant keel or better" },
	{ name = "icy seas", ids = 60390..60400, radius = 3, resist = ICY_RESIST_VARBIT, need = 1, upgrade = "an Eternal brazier" },
	{ name = "gentle rapids", ids = { 60352 }, radius = 2, resist = RAPIDS_RESIST_VARBIT, need = 1, upgrade = "an iron helm or better" },
	{ name = "strong rapids", ids = { 60353 }, radius = 2, resist = RAPIDS_RESIST_VARBIT, need = 2, upgrade = "a stronger helm" },
	{ name = "powerful rapids", ids = { 60354 }, radius = 2, resist = RAPIDS_RESIST_VARBIT, need = 3, upgrade = "a stronger helm" },
	{ name = "deadly rapids", ids = { 60355 }, radius = 2, resist = RAPIDS_RESIST_VARBIT, need = 4, upgrade = "a stronger helm" },
	{ name = "eternal cold", ids = 60401..60408, radius = 3, need = 1 },
	{ name = "sunbaked seas", ids = 60377..60382, radius = 2, need = 1 },
	{ name = "profane waters", ids = 60364..60370, radius = 4, need = 1 },
	{ name = "cursed seas", ids = 60383..60389, radius = 3, need = 1 },
	{ name = "scalding seas", ids = 60409..60414, radius = 3, need = 1 },
}
Sailing.RAPIDS = {
	["Gentle rapids"] = "gentle rapids",
	["Strong rapids"] = "strong rapids",
	["Powerful rapids"] = "powerful rapids",
	["Deadly rapids"] = "deadly rapids",
}
Sailing.FETID_POOLS = { 60359, 60360, 60361, 60362, 60363 }
Sailing.POOL_SLOW = 4
Sailing.HAZARD_MARGIN = 256
Sailing.HAZARD_CHUNK = 512
Sailing.WARNINGS = {
	"not strong enough",
	"No boat can withstand",
	"No hull nor keel",
	"Without an inoculation station",
	"Without a brazier's warmth",
	"sunbaked seas",
}
Sailing.LEARNED_TILES = 6
Sailing.BLOCKER_TILES = 2
Sailing.RETREAT_TILES = 10
Sailing.ESCAPE = "Escape"
Sailing.ESCAPE_ANSWER = "Yes, escape"
Sailing.MAIN_VIEW = 0
```
The varbits and move modes above, and the options of the helm, the sea and the sail controls. `AIM_TILES` are the distances ahead of the bow (half the hull's length ahead of the boat's position) tried, in order, for a heading click: the farthest first, as a person clicks the far end of the water they mean to sail on, down to the nearest for a berth or coast whose farther tiles are all off screen or under an interface, each shortened by the same random 0 to `AIM_JITTER` tiles per heading so the clicks don't land at fixed distances. A tile off screen or hidden is passed over before the mouse moves. Each is tried straight ahead and then `AIM_SIDES` tiles to either side, as long as the tile lies within `AIM_MARGIN` of half a heading's width of the heading's centre line: a tile near the edge of the heading's sector passed the check, but the boat moved before the click landed and the game set the next heading, the same way eight times running, so a creature, an island or the coast in line doesn't block the click. With an NPC that has menu options or a clickable scene object, such as a shipwreck, within `AIM_CLEAR_TILES` of the tile, or the tile within `AIM_CLEAR_TILES` of the bow, the heading is picked from the right-click menu rather than left-clicked even when the hover shows Set heading, because a shark, a flying osprey, a wreck the moving camera slides under the cursor, or the boat's own deck can move under the cursor before the click lands and turn it into another option. NPCs with no options, such as storm clouds, can't take the click, so they don't count. Heading south, the tiles ahead can be under the chatbox, so a heading that finds none turns the camera toward it and tries again; zoomed in closer than `AIM_ZOOM`, those tiles can be off screen or under the sail, so it then zooms out to it and tries once more. While the client reloads the scene, as the boat sails into a new map area, no tile projects: a heading waits up to `WAIT_MS` for it, and gives up if it still can't. `sail_to` sails each leg of its route on that leg's own heading, and switches to the next leg's heading early enough for the turn to end on the next leg: a boat turns one of the 16 headings per game tick (`TICK_MS`) under way or at rest, so it swings round an arc of radius speed over turn rate, and the turn starts that radius times the tangent of half the turn, plus `REACTION_MS` of sailing, before the corner. Speed is measured as it sails, starting from `FULL_SPEED` and `SLOW_SPEED` tiles a second (a 10-tile boat measured 4.15 under full sail and 1.65 with the sails lowered, a turning radius of about 6 and 2.5 tiles, and stopped about 4.5 tiles after un-setting the sails at full speed). A starting lead of 3 tiles let that boat swing a whole radius wide of every sharp corner, which near shipwrecks put its hull into them. Where a corner's full-speed lead is longer than the leg after it, it lowers the sails `BRAKE_TILES` before it starts turning, and it sails with them lowered within `SLOW_GOAL_TILES` of the goal so it stops where it was sent; it raises them again once neither holds. Where even a lowered turn doesn't fit the leg after the corner, it un-sets the sails at the corner, turns in place and sets them again. A leg that lies between two of the 16 headings drifts off its line; the boat lets it drift up to a random `DRIFT_TILES` range (drawn again after each correction), or less where `Host.sea_room` leaves less open water than that plus half the hull's width and a tile, so a narrow channel or a harbour is sailed closely. Past that it steers one heading toward the line (two when it is more than `LOOKAHEAD` off) and keeps that heading until it is back within `REJOIN_TILES`, then returns to the leg's heading. A person sails this way, correcting now and then. Steering for a point a few tiles ahead instead made the wanted heading flip with every tile of drift, so each correction overshot and called for the next one. The camera and the debug drawing still follow the point `LOOKAHEAD` tiles along the route, searching `SEGMENTS_AHEAD` legs for where the boat is. Every other turn is made under way, however sharp: on open water the hull swinging wide only puts the boat a little off the route, which the drift correction takes back, whereas stopping to turn left it idling mid-voyage. A boat that sails more than `OVERSHOOT_TILES` past the end of the last leg stops and routes again, counting as an attempt: past the end, the drift correction only turns a step or two off the leg, which never points back, so a boat that missed a goal by a few tiles sailed on for 165 tiles into a kraken pack. A moving boat coasts on after its sails are un-set, about `COAST_S` seconds' worth of its measured speed (4.5 tiles from full sail, 2 with the sails lowered), so arrival is judged where it will come to rest: it un-sets the sails once that point is within `arrive` of the goal or inside `within`. A fixed 3-tile lead stopped boats with lowered sails 2 tiles short of a parking spot, and a boat at rest within it never moved. A boat that moved under `STUCK_TILES` in `STUCK_MS` while sailing, or never finished a turn, is stuck: it marks the tile just past the bow as blocked for the rest of the script, `BLOCKER_TILES` around (some sea the boat can't sail through, such as near Corsair Cove, is open in the cache's collision, so routing again without it would steer straight back in), reverses for `REVERSE_MS` to 1.5 times that and routes again, up to `ATTEMPTS` times. A boat stuck before it has sailed `BERTH_TILES` from where `sail_to` found it is lying at a berth, where the game won't let it turn, so it reverses out the same way but marks nothing: a blocker there would sit on the dock it returns to. A berthed boat whose bow faces the dock creeps a tile or so forward before it stops, so a smaller distance took it for an obstacle and marked the dock on every departure from Port Roberts. `LEAVE_MS` is the longest it reverses in one go; reversing makes about 0.4 tiles a second in a harbour. Before it sails off from rest, it checks that the whole hull (sampled every `HULL_STEP` tiles, `HULL_SLACK` in from its edges) can turn in place from its heading to that of the first leg at least `CLEAR_LEG_TILES` away, because the route is planned without the boat's heading and near a berth only checks the boat's centre tile. If it can't, it backs out first. After boarding or using the hold, setting a heading also sets the boat sailing, so it runs on several tiles while it turns: where a turn under way wouldn't fit, a short reverse first puts it at rest so it turns in place. To back out it takes the heading it can turn to that soonest frees the turn, or else the one with the longest clear run of up to `BACK_TILES` behind it. The game nudges a turning hull about a quarter of a tile, so the hull check is only a guide: a heading on which the boat hasn't moved for `BLOCKED_MS` is given up for the next best. Without this a skiff that ran into the pocket north-east of Ardougne's berth wedged diagonally, where neither turning nor reversing on that heading moved it, and every attempt repeated both. `TRIM_REACTION_MS` is the range of the pause before trimming. While under way, every `FACE_MS` it turns the camera toward the point it steers for, with `Camera.face`, so the view looks roughly where the boat is going rather than wherever it was left. `HOSTILE` are the sea creatures that attack a boat unprovoked (every kraken and every shark but the bull shark), each with its max hit on a boat with no keel, the radius it notices a boat within (`sense`) and the radius it keeps hitting from once it has (`range`). Pygmy krakens noticed a boat within about 9 to 10 tiles, though not at once (one let a boat pass right over it before its pack struck), and never one passing 10 to 11 tiles away; once one has, its whole pack fires, from up to 11 tiles, and stops once the boat is past about 12. So a route may pass inside a creature's `range`, but every creature whose `range` covers a tile adds `EXPOSED_SLOW` - 1 to the cost of sailing it, so a route that must cross a pack's range crosses where the fewest can fire at once, and its `sense` adds `SENSED_SLOW` - 1 more, so where it can the route doesn't set a pack off at all. A kind has fired at the boat when a projectile lands within `ATTACK_TARGET_TILES` of the player (aboard, the player and the projectiles that hit the boat share the boat's own coordinates, so shots at other boats don't count) from within `ATTACK_SOURCE_TILES` of one of them. From then until `AGGRO_MS` after its kind last fired, its `range` adds `HUNTED_SLOW` - 1 instead, and the first such shot makes `sail_to` plan again at once to get out of range. Sharks bite from beside the boat, so their two radii are the same, and unmeasured. The keel's armour takes that much off every hit, so a creature whose max hit is no more than the armour can't damage the boat (a rune keel stops hammerhead sharks; a dragon keel also stops tiger sharks and pygmy krakens) and is ignored. `BOAT_VARBIT` is the slot of the boat last boarded; each slot's varbits are `SLOT_STRIDE` apart, and `KEEL_VARBIT` (slot 1's) holds its keel tier, 1 for bronze through 7 for dragon, whose armour is `KEEL_ARMOUR`. Creatures that can harm the boat are a cost, not a wall, so a route skirts the edge of a pack when that's cheaper and crosses it when going around would take longer. Walling creatures off sent the boat back and forth as packs moved and new ones came into view, keeping it near them longer than crossing; a hit taken on the edge is cheaper than that. For the same reason only a creature that wasn't weighed when the route was planned and whose radius reaches the route ahead makes `sail_to` plan again, once, weighing it with the rest; creatures already weighed never do. Creatures are told apart by their NPC, not by where they were when the route was planned, since sharks swim several tiles while a long route is sailed: matching by position let a new shark that swam in next to a weighed one pass unnoticed. A new route that would turn the boat `TURN_BACK` directions or more while it's already within a weighed creature's radius where that creature is now is dropped for the one it was on, because turning back through a pack takes more hits than carrying on out of it, and being attacked changes nothing: the boat sails on along its route. While Script debugging is on, `sail_to` shows what it routes by on the `SHOW_LAYER` [DebugDraw](debug_draw.md) layer until it returns: the legs of the planned route still ahead, the point it last steered for, and every danger within `SHOW_TILES` of the boat as a circle in the color of its kind, with only creatures labelled, those the keel makes harmless labelled but not circled, so hazard seas and pools don't crowd the screen with text. It also logs every route it plans, with how many creatures it weighed, so replanning shows in the log.

Hazard seas damage or stop a boat that lacks the upgrade for them; a low-level boat sank in stormy seas. Where they are is decided by the server, but the game marks them with unnamed, unclickable objects placed in the map, which the cache lists, so routes read each `HAZARDS` kind's marker `ids` from the cache (in `HAZARD_CHUNK`-tile squares, once per script, within `HAZARD_MARGIN` tiles of the route's ends) and keep clear of every kind the boat isn't protected against. The boat's protection is its `resist` varbit reaching `need`; kinds without one can't be crossed by any boat yet. Each marker counts as land out to `radius` tiles past its footprint. The markers are dense for most kinds, but storm markers sit 7 to 10 tiles apart and the border of the Storm Tempor was measured 11 tiles beyond the outermost one, hence its wider radius; the other radii and the rapid tiers above gentle are guesses. Charting rapids aren't where the cache places them, so rapids in sight are also matched by name (`RAPIDS`). Fetid pools (`FETID_POOLS`, 1x1 to 3x3) slow even a protected boat a lot; routes cross them only when going around costs more, counting each pool step as `POOL_SLOW` steps, a guess. If the game still warns about a hazard while sailing (a chat message containing one of `WARNINGS`), the boat turns back `RETREAT_TILES` along its wake, avoids `LEARNED_TILES` around the spot for the rest of the script and routes again. Seen from aboard, main-map objects have view `MAIN_VIEW`, the boat's own objects another. `ESCAPE` is the helm option that abandons the boat for the port it's docked at: the boat must then be recovered and task crates in the hold are lost, but the player is safe.

## Sailing.is_aboard

Definition:
```luau
function Sailing.is_aboard(): boolean
```
Whether the player is aboard a player's boat, their own or a friend's.

Example:
```luau
local Sailing = require("@volcren/sailing")

print("aboard:", Sailing.is_aboard())
```

## Sailing.is_navigating

Definition:
```luau
function Sailing.is_navigating(): boolean
```
Whether the player is at the boat's helm, steering it, rather than just aboard.

Example:
```luau
local Sailing = require("@volcren/sailing")

if Sailing.is_aboard() and not Sailing.is_navigating() then
	print("aboard, away from the helm")
end
```

## Sailing.mode

Definition:
```luau
function Sailing.mode(): number?
```
The boat's move mode (varbit 19175), `nil` if unreadable.

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.mode() == Sailing.SAILING)
```

## Sailing.is_under_way

Definition:
```luau
function Sailing.is_under_way(): boolean
```
Whether the boat is sailing, at either speed, or reversing.

Example:
```luau
local Sailing = require("@volcren/sailing")

if Sailing.is_under_way() then
	Sailing.stop()
end
```

## Sailing.boat

Definition:
```luau
function Sailing.boat(): Boat?
```
The boat the player is aboard (`Host.boat`), `nil` when not aboard.

Example:
```luau
local Sailing = require("@volcren/sailing")

local boat = Sailing.boat()
if boat then
	print(boat.x, boat.y, boat.heading)
end
```

## Sailing.position

Definition:
```luau
function Sailing.position(boat: Boat): (number, number)
```
The boat's position in world tiles, with the fraction of a tile it's across.

Example:
```luau
local Sailing = require("@volcren/sailing")

local boat = Sailing.boat()
if boat then
	print(Sailing.position(boat))
end
```

## Sailing.to_sea

Definition:
```luau
function Sailing.to_sea(boat: Boat, fine_x: number, fine_y: number): (number, number)
```
Where a fine point of the boat's own map lies on the sea, in world tiles with the fraction of a tile it's across: turned by the boat's heading about its `centre_x`, `centre_y` and moved to where the boat is. Use it to place the boat's objects, such as a salvaging hook, among the sea's: aboard, a loc of the boat (`view` nil) has its tile in the boat's map, `scene_x * TILE + TILE / 2` across.

Example:
```luau
local Objects = require("@volcren/objects")
local Sailing = require("@volcren/sailing")

local boat = Sailing.boat()
local helm = Objects.find(Sailing.HELM)
if boat and helm and helm[1] then
	print(Sailing.to_sea(boat, helm[1].scene_x * Sailing.TILE + Sailing.TILE / 2, helm[1].scene_y * Sailing.TILE + Sailing.TILE / 2))
end
```

## Sailing.heading_to

Definition:
```luau
function Sailing.heading_to(dx: number, dy: number): number
```
The heading (0 to 2047) that faces a step of `dx`, `dy` tiles.

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.heading_to(0, 1))
```

## Sailing.direction

Definition:
```luau
function Sailing.direction(heading: number): number
```
The nearest of the 16 directions (0 to 15) to a heading; direction `d` is heading `d * 128`.

Example:
```luau
local Sailing = require("@volcren/sailing")

local boat = Sailing.boat()
if boat then
	print(Sailing.direction(boat.heading))
end
```

## Sailing.direction_to

Definition:
```luau
function Sailing.direction_to(boat: Boat, to: Tile): number
```
The direction from the boat to the centre of a tile.

Example:
```luau
local Sailing = require("@volcren/sailing")

local boat = Sailing.boat()
if boat then
	print(Sailing.direction_to(boat, { x = 1850, y = 2905 }))
end
```

## Sailing.navigate

Definition:
```luau
function Sailing.navigate(): boolean
```
Takes the helm with "Navigate" unless already navigating, and waits up to `HELM_MS` until the player is at it: walking back from a sloop's cargo hold took over 3 seconds, and clicking again before then finds "Stop-navigating" on the helm. "Navigate" and "Escape" are picked from the right-click menu, because the crew stand in front of the helm. The game refuses the helm while the player holds cargo. False when not aboard or the helm can't be clicked.

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.navigate())
```

## Sailing.can

Definition:
```luau
function Sailing.can(option: string): boolean
```
Whether the sail controls show a button with that option now. It doesn't open the panel, so it's false while another section is shown.

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.can(Sailing.STOP_BOAT))
```

## Sailing.control

Definition:
```luau
function Sailing.control(option: string): boolean
```
Takes the helm, opens the sailing panel's Facilities section and presses the control with that option, then waits until the move mode is the one `LEADS_TO` gives for that option (any other option waits for any change). The mode follows a press about a tick later, so waiting only for a change let an un-set return on the change a speed press just before it made, and the next press then hit the button the un-set had since turned into. Set sails always resumes at full sail, even after the sails were lowered.

Example:
```luau
local Sailing = require("@volcren/sailing")

if Sailing.control(Sailing.SET_SAILS) then
	Sailing.control(Sailing.RAISE_SPEED)
end
```

## Sailing.stop

Definition:
```luau
function Sailing.stop(): boolean
```
Un-sets the sails, or stops a reversing boat, and waits until it has stopped drifting.

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.stop())
```

## Sailing.set_heading

Definition:
```luau
function Sailing.set_heading(direction: number): boolean
```
Takes the helm and sets the heading to one of the 16 directions by clicking the sea that way. It doesn't wait for the turn. When something else shares the spot (a bird, a ship), it picks "Set heading" from the menu. With no sea that way on screen, even zoomed out to `AIM_ZOOM`, it returns false, as when heading into land.

Example:
```luau
local Sailing = require("@volcren/sailing")

Sailing.set_heading(8)
```

## Sailing.can_trim

Definition:
```luau
function Sailing.can_trim(): boolean
```
Whether a gust is blowing, so the sails can be trimmed now.

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.can_trim())
```

## Sailing.trim

Definition:
```luau
function Sailing.trim(): boolean
```
Trims the sails during a gust, after a short pause, and waits until the gust is used. False when no gust is blowing.

Example:
```luau
local Sailing = require("@volcren/sailing")

if Sailing.can_trim() then
	Sailing.trim()
end
```

## Sailing.route

Definition:
```luau
function Sailing.route(to: Tile): ({ Tile }?, string?)
```
A sea route for the player's boat to `to` (`Host.sea_route` with its hull): the tiles where it changes course, without its own tile. A `to` on land or too close to it ends at the nearest water the boat fits. A `to` the hull can't reach at all, such as a berth in a pocket narrower than the boat, ends at the closest reachable water within 24 tiles of it. It keeps clear of `dangers(to)`. With no route, `why` says so; when only hazards the boat isn't protected against are in the way, it names each one and the upgrade it needs.

Example:
```luau
local Sailing = require("@volcren/sailing")

local legs, why = Sailing.route({ x = 1995, y = 2790 })
print(legs and #legs, why)
```

## Sailing.dangers

Definition:
```luau
function Sailing.dangers(to: Tile): { Host.Danger }
```
What `route` keeps clear of on the way from the boat to `to`: the `HOSTILE` sea creatures in sight that can harm the boat (`harms`), as slow water over their `range` and `sense` (see the settings above); rapids in sight too strong for the boat; the cached markers of every hazard the boat isn't protected against; spots where the game warned about a hazard this script; and the fetid pools, as slow water covering each pool.

Example:
```luau
local Sailing = require("@volcren/sailing")

for _, danger in ipairs(Sailing.dangers({ x = 3090, y = 2740 })) do
	print(danger.x, danger.y, danger.radius)
end
```

## Sailing.sail_to

Definition:
```luau
function Sailing.sail_to(to: Tile, options: SailOptions?): (boolean, string?)
```
Sails the player's boat to within `arrive` tiles of where `route` ends (default `ARRIVE`), or until its tile is inside `within` when that is given, and stops it there, routing around land. Already inside `within`, it doesn't move. A `to` on land, such as a gangplank, routes to the nearest water the hull fits, so `within` is how a caller says where it's close enough. From a berth with no route, or without room for the hull to turn onto it, it reverses out first. It sets the heading again when the boat settles on a direction other than the one it aimed for, since a heading click can land on the wrong one. It trims the sails at every gust on the way, and routes again whenever rapids too strong for the boat, or a hostile creature it didn't plan for, come into sight on the way ahead, steering around them rather than stopping. If the game warns about a hazard anyway, it turns back out of it and routes around the spot; if a hostile creature attacks the boat, it sails on along its route. When only hazards the boat can't cross stand between it and `to`, it stops and returns false with why, naming them and the upgrades they need; retrying won't help until the boat is upgraded. Gives up after `timeout_ms` (default `SAIL_TIMEOUT_MS`), or when a heading can't be set, leaving the boat stopped. It doesn't dock. `underway`, if given, is called between steering looks, for work done at the helm while sailing, such as ordering crew repairs; keep it short, because the boat isn't steered while it runs. With `stop` false it arrives without stopping the boat, for a caller whose next action takes the player off the helm, such as opening the cargo hold, which stops the boat by itself; the boat sails on until then, so a missed click carries it on. Don't use it at a port: at Ardougne that ran the boat into a pocket it couldn't turn in. `done`, if given, ends the voyage early: it is asked about the boat placed where it will come to rest (the boat itself when already at rest), and once it says yes the boat stops there, for a caller that will take any of many places, such as anywhere a boat's hooks reach two wrecks, rather than one tile. `avoid`, if given, returns extra dangers the game shows but the route can't know, such as a charging storm cloud; it is read when routing and between steering looks, and the boat routes again around any that come to stand on its way.

Example:
```luau
local Sailing = require("@volcren/sailing")

local sailed, blocked = Sailing.sail_to({ x = 1995, y = 2790 })
if blocked then
	print("can't get there:", blocked)
elseif not sailed then
	print("didn't get there")
end
```

## Sailing.escape

Definition:
```luau
function Sailing.escape(): boolean
```
Abandons the boat with the helm's "Escape", returning the player to the port the boat was docked at. The game first warns that the boat will be lost and asks; this answers with the option starting `ESCAPE_ANSWER`. The boat has to be recovered from a shipwright, and the task crates in its hold are lost, so it's for when staying aboard would kill the player. True once the player is off the boat.

Example:
```luau
local Player = require("@volcren/player")
local Sailing = require("@volcren/sailing")

local hp, max = Player.hitpoints()
if hp and max and hp < max / 4 then
	Sailing.escape()
end
```

## Sailing.armour

Definition:
```luau
function Sailing.armour(): number
```
The flat armour of the last boarded boat's keel, from `KEEL_ARMOUR`: what it takes off each hit a sea creature lands on the boat. 0 when no boat was boarded.

Example:
```luau
local Sailing = require("@volcren/sailing")

print("keel armour", Sailing.armour())
```

## Sailing.harms

Definition:
```luau
function Sailing.harms(name: string, armour: number?): boolean
```
Whether the `HOSTILE` sea creature called `name` can damage the boat: its max hit is above `armour` (the boat's own `armour()` by default). False for any other name.

Example:
```luau
local Sailing = require("@volcren/sailing")

print("avoid tiger sharks", Sailing.harms("Tiger shark"))
```

## Sailing.protected

Definition:
```luau
function Sailing.protected(hazard: Hazard): boolean
```
Whether the boat the player is aboard is upgraded enough to cross `hazard`, one of `HAZARDS`. Off a boat, the resistance varbits read 0.

Example:
```luau
local Sailing = require("@volcren/sailing")

for _, hazard in ipairs(Sailing.HAZARDS) do
	print(hazard.name, Sailing.protected(hazard))
end
```

## Sailing.set_zoom_range

Definition:
```luau
function Sailing.set_zoom_range(min_percent: number, max_percent: number)
```
Sets the zoom range kept while aboard, as a percent (clamped 0-100) of the camera's range aboard, from `Camera.BOAT_ZOOM_MIN` (farthest); `ZOOM_PERCENT` by default. Stores raw values in `Sailing.zoom` (`min`, `max`), which `sail_to` and the antiban zoom tasks (`Antiban.zoom_range`) keep to while the player is aboard, apart from the on-foot range.

Example:
```luau
local Sailing = require("@volcren/sailing")

Sailing.set_zoom_range(0, 25)
```

## Sailing.apply_zoom

Definition:
```luau
function Sailing.apply_zoom(): boolean
```
Zooms into `Sailing.zoom` when the camera is outside it, to a random level leaning toward the nearer end. `sail_to` calls it before it sails. False when the zoom can't be read or set.

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.apply_zoom())
```

## Sailing.is_sailing

Definition:
```luau
function Sailing.is_sailing(): boolean
```
Whether the boat sails forward, under full sail (`SAILING`) or with the sails lowered (`SLOW`).

Example:
```luau
local Sailing = require("@volcren/sailing")

print(Sailing.is_sailing())
```
