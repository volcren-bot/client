# Quetzal

The quetzal transport map: opened by "Travel" on Renu (group 874) or "Signal" on a quetzal whistle (group 949). Both maps share a layout, so every function works on whichever is open. Site names come from each marker's `action` in memory, with no mouse movement; a marker without one is hovered once and its name kept until the script ends. The map has no keyboard shortcuts, so sites are always clicked. Works like `Main.Interfaces.Mainscreen.Chartering`.

```luau
local Quetzal = require("@volcren/quetzal")
```

A `Marker` has `index` (its place among the map's children), `area` (the widget to click), `here` (the site you are at) and `built` (false when the site's landing site hasn't been built).

Six sites (`BUILDABLE`) must be built before a quetzal lands there, from Renu or a whistle; the rest are built from the start. The map draws a lock over each unbuilt site as an extra child at the marker's position, after all the markers, so `markers` reads those as `built = false` rather than as markers. Clicking an unbuilt site closes the map with "You haven't built a landing site at that destination yet." and goes nowhere. Outside the map, bit N of varp 4182 is set once site N is built, where N is the site's place in map order (1 is the first), the same numbering as varbit 9950; this is the game's own check in clientscript 5015.

The client never receives the whistle's charges except as chat lines ("Your quetzal whistle has N charges remaining." after every flight or "Check", "Your whistle has no charges." when empty), so `Quetzal.charges` reads and tracks them from chat. "Last-destination" flies to the site in varbit 9950 (1 is the map's first marker), so it survives manual flights and restarts.

Every whistle flight the walker takes recharges first when `recharge_due` says so (`Transports.whistle`), so no script handles charges itself. The recharge point is picked once per whistle and recharge: the basic whistle recharges at 2 charges 40% of the time, the enhanced at 2 to 5 and the perfected at 5 to 10 (`Biometrics.random_mode_integer`, so most often the low end), and all of them on the last charge. The imbued perfected whistle has no charges to track. With no bank in reach around the player, a whistle with a charge left flies to the Hunter Guild first and takes the meat from the guild's own bank, so it never travels to another bank only to fly to the guild afterwards. Next to a bank the meat comes from there before the flight, and an empty whistle gets it from the quickest bank to get to.

## Constants

Definition:
```luau
Quetzal.GROUP = 874
Quetzal.WHISTLE_GROUP = 949
Quetzal.MARKERS = 12
Quetzal.HERE = 13
Quetzal.CLOSE = 18
Quetzal.NPC = "Renu"
Quetzal.OPTION = "Travel"
Quetzal.WHISTLES = { 29271, 29273, 29275, 33120 }
Quetzal.WHISTLE_OPTION = "Signal"
Quetzal.INVENTORY = 93
Quetzal.LAST_OPTION = "Last-destination"
Quetzal.LAST_VARBIT = 9950
Quetzal.CHARGES_PATTERN = "^Your quetzal whistle has (%d+) charges? remaining"
Quetzal.EMPTY_MESSAGE = "Your whistle has no charges."
Quetzal.CHECK_OPTION = "Check"
Quetzal.BUILT_VARP = 4182
Quetzal.BUILDABLE = { "Cam Torum Entrance", "Colossal Wyrm Remains", "Outer Fortis", "Fortis Colosseum", "Salvager Overlook", "Kastori" }
Quetzal.OPEN_TIMEOUT_MS = 3000
Quetzal.HOVER_TIMEOUT_MS = 800
Quetzal.CONFIRM_TIMEOUT_MS = 4000
Quetzal.CHECK_TIMEOUT_MS = 2400
Quetzal.POLL_MS = 50
Quetzal.SETTLE_MS = 150
Quetzal.OPEN_SETTLE_MS = { 250, 500 }
Quetzal.ASK_LIMIT = 6
Quetzal.ASK_RANGE = 12
Quetzal.TRANSPORT = "Quetzal whistle"
Quetzal.CAPACITY = {
	["Basic quetzal whistle"] = { max = 5, recharge_at = { 2, 2 }, chance = 0.4 },
	["Enhanced quetzal whistle"] = { max = 20, recharge_at = { 2, 5 }, chance = 1 },
	["Perfected quetzal whistle"] = { max = 50, recharge_at = { 5, 10 }, chance = 1 },
}
Quetzal.MEATS = { { name = "Raw dashing kebbit", charges = 3 }, ... }
Quetzal.MEAT_NAMES = { ["Raw dashing kebbit"] = true, ... }
Quetzal.PITRI = { id = 13135, option = "Recharge-whistle", tile = { x = 1558, y = 3046, plane = 2 } }
Quetzal.GUILD_BANK = { x = 1544, y = 3040, plane = 0 }
Quetzal.GUILD_RADIUS = 40
Quetzal.LAND_TIMEOUT_MS = 12000
Quetzal.RECHARGE_SETTLE_MS = { 1200, 2000 }
```
Widget ids, the NPC, whistle ids and options, the inventory container, the last-site varbit, the charge chat lines, the built-sites varp and the sites that need building, and timings. `ASK_LIMIT` and `ASK_RANGE` bound the hover search for a nameless Renu.

For recharging: the whistle's name in the transport data (for `exclude`); each chargeable whistle's maximum, its recharge point range and the chance of using that range rather than the last charge; the meats Soar Leader Pitri takes and the charges each gives, best first; Pitri's NPC id, option and tile; where to stand for the guild's bank; how near Pitri's tile a whistle flight counts as landed, and how long it waits; the pause for Pitri to take the meat. `CAPACITY`, `MEATS` and `MEAT_NAMES` are frozen.

## Quetzal.is_open

Definition:
```luau
function Quetzal.is_open(): boolean
```
Whether either map is open.

## Quetzal.wait_open

Definition:
```luau
function Quetzal.wait_open(timeout_ms: number?): boolean
```
Waits up to `timeout_ms` (default `OPEN_TIMEOUT_MS`) for the map. False on timeout.

## Quetzal.markers

Definition:
```luau
function Quetzal.markers(): { Marker }?
```
The visible markers in map order, including the current site and unbuilt ones, without the locks drawn over them. Nil when the map isn't open.

## Quetzal.hover_name

Definition:
```luau
function Quetzal.hover_name(marker: Marker): string?
```
Hovers the marker and returns the site name the menu offers, nil if no menu shows within `HOVER_TIMEOUT_MS`.

## Quetzal.names

Definition:
```luau
function Quetzal.names(): { [number]: string }?
```
Site names keyed by marker `index` (not a sequence). Unread markers are hovered; a name another marker already has is re-read once and dropped if it repeats. Nil when the map isn't open.

Example:
```luau
for index, name in pairs(Quetzal.names() or {}) do
	print(index, name)
end
```

## Quetzal.find

Definition:
```luau
function Quetzal.find(name: string): Marker?
```
The marker for `name`, case-insensitive. An exact match wins; otherwise a substring match either way counts only if exactly one site fits. Hovers unread markers as needed.

## Quetzal.select

Definition:
```luau
function Quetzal.select(site: Site): boolean
```
Hovers the site's marker, clicks only if the menu offers that site, and waits for the map to close. On the whistle map this takes one off the tracked charges. False when the site isn't found, isn't built (without clicking), the menu disagrees, or the map stays open. Doesn't wait for the flight.

Example:
```luau
assert(Quetzal.open(), "couldn't open the quetzal map")
assert(Quetzal.select(Quetzal.Site.Aldarin), "couldn't choose Aldarin")
```

## Quetzal.Site

Definition:
```luau
export type Site = "Civitas illa Fortis" | "The Teomat" | "Sunset Coast" | "Hunter Guild" | "Cam Torum Entrance"
	| "Colossal Wyrm Remains" | "Outer Fortis" | "Fortis Colosseum" | "Aldarin" | "Quetzacalli Gorge"
	| "Salvager Overlook" | "Tal Teklan" | "Auburnvale" | "Kastori"
```
Every landing site in map order. `Quetzal.Site` is a frozen table keyed without spaces (`Quetzal.Site.CamTorumEntrance`, `Quetzal.Site.CivitasillaFortis`).

## Quetzal.is_built

Definition:
```luau
function Quetzal.is_built(name: string): boolean
```
Whether a quetzal can land at the site, from varp 4182 without opening the map. `name` matches case-insensitively, exactly or as a substring either way that fits one site ("Cam Torum"). False for a name that fits no site or several.

Example:
```luau
if Quetzal.is_built(Quetzal.Site.Kastori) then
	assert(Quetzal.open() and Quetzal.select(Quetzal.Site.Kastori), "couldn't fly to Kastori")
end
```

## Quetzal.close_button

Definition:
```luau
function Quetzal.close_button(): Widget?
```
The close button, nil when the map isn't open.

## Quetzal.close

Definition:
```luau
function Quetzal.close(key_probability: number?): boolean
```
Closes the map via `Toplevel.close`: Escape with chance `key_probability` (nil or 0 uses the biometric), else the close button. True when closed, also if it wasn't open.

## Quetzal.nearest

Definition:
```luau
function Quetzal.nearest(): Npc?
```
The nearest NPC named Renu. The client often gives Renu an empty name, so failing that it hovers up to `ASK_LIMIT` nameless NPCs within `ASK_RANGE` tiles, nearest first, and returns the one whose own menu entries offer "Travel" on Renu, read the moment the hover lands: a few hundred milliseconds later the menu often lists only Walk here. Nil when none.

## Quetzal.open

Definition:
```luau
function Quetzal.open(npc: Npc?, walk: boolean?): boolean
```
Clears other interfaces with Escape, uses "Travel" on `npc` or the nearest Renu (walking closer unless `walk` is false), and waits for the map. True when open, also if it already was.

Example:
```luau
if Quetzal.open() then
	print(Quetzal.find("Kastori") ~= nil)
	Quetzal.close()
end
```

## Quetzal.last_destination

Definition:
```luau
function Quetzal.last_destination(): Site?
```
The site "Last-destination" flies to, from varbit 9950. Nil when unset or unknown.

## Quetzal.is_last

Definition:
```luau
function Quetzal.is_last(name: string): boolean
```
Whether the last destination matches `name`, case-insensitive, substring either way ("Cam Torum").

## Quetzal.fly_last

Definition:
```luau
function Quetzal.fly_last(npc: Npc?, walk: boolean?): boolean
```
Uses "Last-destination" on `npc` or the nearest Renu, walking closer unless `walk` is false. True when clicked; doesn't wait for the flight.

Example:
```luau
if Quetzal.is_last("Aldarin") then
	Quetzal.fly_last()
end
```

## Quetzal.whistle_slot

Definition:
```luau
function Quetzal.whistle_slot(): number?
```
The inventory slot of a quetzal whistle, nil when none is held.

## Quetzal.charges

Definition:
```luau
function Quetzal.charges(cached: boolean?): number?
```
The whistle's charges. By default uses "Check" and waits up to `CHECK_TIMEOUT_MS` for the chat line. With `cached`, returns the count tracked from chat (any flight or "Check" line seen since or before the script started, minus flights this module sent) and only checks when nothing is tracked yet. Nil when no whistle is held or no line arrived. The tracked count can lag recharges or a swapped whistle until the next line.

Example:
```luau
if (Quetzal.charges(true) or 0) > 0 then
	Quetzal.signal_last()
end
```

## Quetzal.set_charges

Definition:
```luau
function Quetzal.set_charges(charges: number)
```
Sets the tracked count to `charges`, for changes no chat line reports, such as a recharge at Soar Leader Pitri. Chat lines from before the call no longer apply, by their time, even if they weren't read yet; later "Check" or flight lines replace it.

Example:
```luau
Quetzal.set_charges(5)
print(Quetzal.charges(true))
```

## Quetzal.signal

Definition:
```luau
function Quetzal.signal(): (boolean, string?)
```
Clears other interfaces with Escape, uses "Signal" on the whistle and waits for the map. True when open, also if it already was; otherwise false and the reason. An empty whistle shows as a map that doesn't open.

Example:
```luau
local ok, why = Quetzal.signal()
assert(ok, why)
assert(Quetzal.select(Quetzal.Site.Aldarin), "couldn't choose Aldarin")
```

## Quetzal.signal_last

Definition:
```luau
function Quetzal.signal_last(): boolean
```
Uses "Last-destination" on the whistle and takes one off the tracked charges. True when clicked. Doesn't wait for the flight, and an empty whistle only says so in chat, so check your position.

## Quetzal.whistle

Definition:
```luau
export type Capacity = { max: number, recharge_at: { number }, chance: number }
function Quetzal.whistle(): (string?, Capacity?)
```
The name of the whistle in the inventory and its `CAPACITY` entry, nil for a whistle without charges. Both nil when none is held.

Example:
```luau
local name, capacity = Quetzal.whistle()
print(name, capacity and capacity.max)
```

## Quetzal.recharge_due

Definition:
```luau
function Quetzal.recharge_due(): boolean
```
Whether the held whistle is at or below its recharge point, picking the point first if there is none yet. May use "Check" (`Quetzal.charges(true)`). Always false after a recharge found no meat this run.

Example:
```luau
if Quetzal.recharge_due() then
	Quetzal.recharge()
end
```

## Quetzal.at_guild

Definition:
```luau
function Quetzal.at_guild(): boolean
```
Whether the player is within `GUILD_RADIUS` tiles of Soar Leader Pitri, which counts as having landed at the Hunter Guild.

Example:
```luau
if Quetzal.at_guild() then
	print("at the Hunter Guild")
end
```

## Quetzal.recharge

Definition:
```luau
function Quetzal.recharge(): (boolean, string?)
```
Fills the whistle up at Soar Leader Pitri. Unnoted meat already held counts first; the rest is withdrawn at a bank, most charges per item first, with one more item when that falls short. When the meat needs more slots than are free, everything but the whistle is deposited first and noted. The bank is one already in reach around the player, else the guild's after flying there, else with no charge left the quickest to get to. Then it flies to the Hunter Guild if it isn't there yet and a charge is left, walks to Pitri and uses `Recharge-whistle`. Afterwards the guild's bank, walked to because a teleport to another bank can look a tick or two quicker, takes back withdrawn meat Pitri didn't use and gives back what was deposited, noted items as notes. Items are withdrawn in their old slot order, a run of the same item in one withdrawal, so the bank fills the slots as they were; `InventoryLayout.reorder` then fixes any left out of place (around a slot that was empty). Walks never use the whistle. Raises when the deposited items can't be taken back. False and the reason when no bank opens, the bank has no meat (`recharge_due` is false from then on), the walk fails or Pitri takes nothing.

Example:
```luau
local ok, why = Quetzal.recharge()
print(ok, why)
```
