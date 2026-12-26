# SailingSidepanel

The sailing panel (group 937, `sailing_sidepanel` in the cache), shown in the combat tab in place of the combat options: the boat's name and hull health, and the Facilities, Stats and Crewmates sections.

```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")
```

The combat tab shows either the sailing panel or the combat options (group 593), and each has a "View" button in its top left corner that switches to the other: "Combat Options" on the panel, "Sailing Options" on the combat options. The tab's button is named after the view it shows. Varbit 19151 (`sailing_sidepanel_visible`) says whether the panel is the one shown, and varbit 19153 (`sailing_sidepanel_visible_from_combat_tab`) whether the panel can be shown at all; it stays 1 off a boat, where the panel says "Not on boat" with empty stats. The game shows the panel by itself on boarding and the combat options on disembarking. [Combat](combat.md)'s `open` switches back to the combat options, so combat code works aboard.

The open section is varbit 19152 (`sailing_sidepanel_tabs`): 0 Facilities, 1 Stats, 2 Crewmates. It's kept while the combat options show, and across boarding. The hull health is varbits 19181 and 19177 (`sailing_sidepanel_boat_hp` and `_hp_max`), which keep the last boat's health after disembarking, so `hp` reads them only aboard. Boats don't regenerate.

A raft has no hull repairs row, so a kit in its hold can't be used from there and has to be applied from the inventory; applying one doesn't take the player off the helm or slow the boat. The game uses up a kit applied at full health.

Repairs come from repair kits. The player can "Apply" one from the inventory, or a crewmate applies one from the cargo hold when assigned to hull repairs on the Facilities section: the row's "Assign" opens a crew list, and assigning a crewmate there spends one kit, after which they go back to what they were doing and the row offers "Assign" again. The player can keep steering meanwhile, which is why `repair` uses the crew. A crewmate heals a kit's amount plus a bonus that grows with their Deckhandiness (the "D" in their row), so `repair` picks the handiest one free. Varbit 19210 (`sailing_sidepanel_repairkits`) is the hitpoints the kits in the hold can heal, shown on the row as "Repairs: N HP" or "No kits"; the game refuses crew repairs at 0.

## Constants

Definition:
```luau
SailingSidepanel.GROUP = 937
SailingSidepanel.HEADER = 1
SailingSidepanel.COMBAT_INDEX = 11
SailingSidepanel.NAME = 2
SailingSidepanel.CONTROLS = 25
SailingSidepanel.COMBAT_GROUP = 593
SailingSidepanel.SAILING_CHILD = 48
SailingSidepanel.VIEW_OPTION = "View"
SailingSidepanel.SECTION_BUTTONS = { facilities = 33, stats = 34, crewmates = 35 }
SailingSidepanel.SECTION_OPTIONS = { facilities = "Facilities", stats = "Stats", crewmates = "Crewmates" }
SailingSidepanel.SECTIONS = { [0] = "facilities", [1] = "stats", [2] = "crewmates" }
SailingSidepanel.AVAILABLE_VARBIT = 19153
SailingSidepanel.SHOWN_VARBIT = 19151
SailingSidepanel.SECTION_VARBIT = 19152
SailingSidepanel.HP_VARBIT = 19181
SailingSidepanel.HP_MAX_VARBIT = 19177
SailingSidepanel.REPAIR_HP_VARBIT = 19210
SailingSidepanel.VIEWPORT = 24
SailingSidepanel.ROWS = 27
SailingSidepanel.CREW_VIEWPORT = 19
SailingSidepanel.CREW_BUTTONS = 20
SailingSidepanel.CREW_ROWS = 21
SailingSidepanel.BACK = 29
SailingSidepanel.REPAIRS_ROW = "Repairs:"
SailingSidepanel.ASSIGN_OPTION = "Assign"
SailingSidepanel.UNASSIGN_OPTION = "Unassign"
SailingSidepanel.BACK_OPTION = "Back"
SailingSidepanel.DECKHANDINESS = "D(%d+)"
SailingSidepanel.HOOK_ICON = 7073
SailingSidepanel.CREW_SLOT_VARBIT = 19468
SailingSidepanel.CREW_POSITION_VARBIT = 19478
SailingSidepanel.CREW_SLOTS = 5
SailingSidepanel.MAX_SCROLLS = 8
SailingSidepanel.MAX_STILL_SCROLLS = 2
SailingSidepanel.BOAT_TYPE_VARBIT = 19259
SailingSidepanel.RAFT = 0
SailingSidepanel.KIT = "repair kit"
SailingSidepanel.APPLY_OPTION = "Apply"
SailingSidepanel.SWITCH_TIMEOUT_MS = 2400
SailingSidepanel.POLL_MS = 100
SailingSidepanel.SCROLL_TIMEOUT_MS = 800
SailingSidepanel.SCROLL_POLL_MS = 40
```
The interface piece numbers: the panel's header with its "View Combat Options" button at `COMBAT_INDEX`, the boat's name, the Facilities section's sail controls (used by [Sailing](sailing.md)), and the combat options' "View Sailing Options" button. Then the section buttons and their options, the section varbit's values, the varbits described above, and the waits for a switch and between looks. The Facilities section shows its rows' texts in `ROWS` and their buttons in `CONTROLS`, matched by height, inside the scrolling `VIEWPORT`, which is scrolled with the mouse wheel, at most `MAX_SCROLLS` times, when a row's button isn't wholly inside it (on a sloop the second salvaging hook's sits a few pixels below); after each scroll it waits up to `SCROLL_TIMEOUT_MS` for the list to move and settle, and gives up after `MAX_STILL_SCROLLS` in a row that moved nothing; a facility's crew list scrolls the same way in `CREW_VIEWPORT`, whose fourth crewmate is hidden behind "Back" until it does, and shows its buttons in `CREW_BUTTONS`, each crewmate's name and levels in `CREW_ROWS`, and "Back" in `BACK`, and the rows are hidden while it shows. A row is told by its facility icon, the sprite of the row's picture: `HOOK_ICON` for a salvaging hook. The crew are varbits `CREW_SLOT_VARBIT` + slot - 1 (`sailing_crew_slot_1` on, the crewmate in each of the `CREW_SLOTS`, 0 for none) and `CREW_POSITION_VARBIT` + slot - 1 (`sailing_crew_slot_1_position` on, the job they were given: 0 none, 10 a skiff's hook, 13 and 14 a sloop's first and second hook). The crew list shows the crew in slot order, each with "Assign", after an "Unassign" row.

## SailingSidepanel.is_available

Definition:
```luau
function SailingSidepanel.is_available(): boolean
```
Whether the combat tab can show the sailing panel.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.is_available())
```

## SailingSidepanel.is_shown

Definition:
```luau
function SailingSidepanel.is_shown(): boolean
```
Whether the combat tab shows the sailing panel rather than the combat options, whichever tab is open.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.is_shown())
```

## SailingSidepanel.is_open

Definition:
```luau
function SailingSidepanel.is_open(): boolean
```
Whether the combat tab is open and shows the sailing panel.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.is_open())
```

## SailingSidepanel.section

Definition:
```luau
export type Section = "facilities" | "stats" | "crewmates"

function SailingSidepanel.section(): Section?
```
The panel's section, also while the combat options show. Nil when the panel isn't available.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.section())
```

## SailingSidepanel.hp

Definition:
```luau
function SailingSidepanel.hp(): (number?, number?)
```
The boat's hull health and its most, whether the panel is open or not. Nil off a boat.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

local hp, max = SailingSidepanel.hp()
print(hp, max)
```

## SailingSidepanel.repair_hp

Definition:
```luau
function SailingSidepanel.repair_hp(): number
```
The hitpoints the repair kits in the boat's cargo hold can heal; 0 with none.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.repair_hp())
```

## SailingSidepanel.boat_name

Definition:
```luau
function SailingSidepanel.boat_name(): string?
```
The name of the boat the player is aboard, from the panel. Nil off a boat or when the panel isn't open.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

if SailingSidepanel.open() then
	print(SailingSidepanel.boat_name())
end
```

## SailingSidepanel.open

Definition:
```luau
function SailingSidepanel.open(): boolean
```
Opens the combat tab via `SidePanels.open` and, when it shows the combat options, clicks "View Sailing Options". `true` once the panel shows; `false` when it isn't available or didn't show.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.open())
```

## SailingSidepanel.open_combat

Definition:
```luau
function SailingSidepanel.open_combat(): boolean
```
Opens the combat tab via `SidePanels.open` and, when it shows the sailing panel, clicks "View Combat Options". `true` once the combat options show. `Combat.open` does the same.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.open_combat())
```

## SailingSidepanel.open_section

Definition:
```luau
function SailingSidepanel.open_section(section: Section): boolean
```
Opens the panel and clicks `section`'s button unless it's already open. `true` once `section` shows.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.open_section("stats"))
```

## SailingSidepanel.control_button

Definition:
```luau
function SailingSidepanel.control_button(option: string): Widget?
```
The shown button in Facilities whose action is `option`, such as `Sailing.SET_SAILS`, wheel-scrolled into the list's viewport first, since the sail controls scroll with the facility rows and `assign` or `repair` can leave them above it. Backs out of an open crew list first. nil when the panel isn't on Facilities, no such button shows or it can't be scrolled into view. `Sailing.control` clicks through it.

Example:
```luau
local Sailing = require("@volcren/sailing")
local SailingSidepanel = require("@volcren/sailing_sidepanel")

if SailingSidepanel.open_section("facilities") then
	print(SailingSidepanel.control_button(Sailing.SET_SAILS) ~= nil)
end
```

## SailingSidepanel.repair

Definition:
```luau
function SailingSidepanel.repair(): boolean
```
Orders one repair. On a raft, which has no crew repairs, it applies a kit from the inventory with `apply_kit`. On any other boat it assigns the free crewmate with the most Deckhandiness to hull repairs, who then spends one kit from the cargo hold. Opens the panel on Facilities. The hitpoints land a couple of seconds after it returns; call again for the next kit once `repair_hp` has dropped. False with no kits in the hold, no free crewmate (it backs out of the crew list) or a repairs row it can't scroll into view.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

local hp, max = SailingSidepanel.hp()
if hp and max and hp < max / 2 then
	SailingSidepanel.repair()
end
```

## SailingSidepanel.has_crew_repairs

Definition:
```luau
function SailingSidepanel.has_crew_repairs(): boolean
```
Whether the boat boarded last can be repaired by its crew from the cargo hold, which is every type but the raft. False means its kits belong in the inventory.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.has_crew_repairs())
```

## SailingSidepanel.apply_kit

Definition:
```luau
function SailingSidepanel.apply_kit(): boolean
```
Applies the first repair kit in the inventory to the boat and waits until it's used up. It spends the kit even at full health, so check `hp` first. False with no kit in the inventory.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

local hp, max = SailingSidepanel.hp()
if hp and max and hp < max / 2 then
	SailingSidepanel.apply_kit()
end
```

## SailingSidepanel.crewmate

Definition:
```luau
function SailingSidepanel.crewmate(slot: number): number
```
Which crewmate is in crew slot `slot` (1 to `CREW_SLOTS`), 0 for none.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.crewmate(1))
```

## SailingSidepanel.crew_position

Definition:
```luau
function SailingSidepanel.crew_position(slot: number): number
```
The job the crewmate in slot `slot` was given, 0 for none. A player taking a crewmate's place at a facility, as by "Deploy" on a manned hook, sends them back to 0.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

print(SailingSidepanel.crew_position(1) == 13)
```

## SailingSidepanel.assign

Definition:
```luau
function SailingSidepanel.assign(icon: number, nth: number?, skip: { [number]: boolean }?): boolean
```
Assigns the crewmate with the most Deckhandiness to the `nth` (default 1) Facilities row, from the top, whose icon is `icon`, leaving out the crew slots in `skip`, such as those already at another hook, whom the list would otherwise move. Opens the panel on Facilities, backs out of a crew list left open, and scrolls the row's button into view. True once the list closes; the crewmate walks to the facility a moment later. False, after backing out, when no crewmate is left to pick, or when no such row shows.

Example:
```luau
local SailingSidepanel = require("@volcren/sailing_sidepanel")

if SailingSidepanel.assign(SailingSidepanel.HOOK_ICON, 1) then
	SailingSidepanel.assign(SailingSidepanel.HOOK_ICON, 2, { [1] = true })
end
```
