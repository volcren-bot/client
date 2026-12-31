# Obelisk

The Wilderness obelisks: four stones around a 3 x 3 grid; activating one teleports everyone on the grid. A known landing needs "Set Destination" (Wilderness hard diary), a row of the list (group 187 or 947, the generic lists `LISTS` holds, told apart from other menus by `TITLE_TEXT`), then "Teleport to Destination" from the grid; plain "Activate" picks any of the six at random, the one you stand at included, and the chooser weighs it that way (see `Transports.hub`). Another player activating first decides for everyone. A Tele Block stops you being teleported. House obelisks aren't supported.

```luau
local Obelisk = require("@volcren/obelisk")
```

## Constants

Definition:
```luau
Obelisk.LISTS = {
	{ group = 187, title = 0, title_index = 1, list = 3, close = 4 },
	{ group = 947, title = 3, title_index = 3, list = 9, close = 3, close_index = 4 },
}
Obelisk.TITLE_TEXT = "Select Obelisk destination"
Obelisk.OBJECT = "Obelisk"
Obelisk.SET = "Set Destination"
Obelisk.TELEPORT = "Teleport to Destination"
Obelisk.ACTIVATE = "Activate"
Obelisk.RANGE = 8
Obelisk.OPEN_TIMEOUT_MS = 5000
Obelisk.CLOSE_TIMEOUT_MS = 3000
Obelisk.POLL_MS = 50
Obelisk.SETTLE_MS = { 250, 500 }
Obelisk.GRID_TIMEOUT_MS = 4000
Obelisk.START_TIMEOUT_MS = 6000
```
Widget ids of both lists, the title, object name and options, stone search radius in tiles, open/close waits, poll rate, settle after opening, the walk-back timeout, and how long a click may take to activate the stones.

## Obelisk.Level

Definition:
```luau
export type Level = "Level 13 Wilderness" | "Level 19 Wilderness" | "Level 27 Wilderness" | "Level 35 Wilderness" | "Level 44 Wilderness" | "Level 50 Wilderness"
```
The list's rows. `Obelisk.Level` is a frozen table of them (`Obelisk.Level.Level19`).

## Obelisk.stones

Definition:
```luau
function Obelisk.stones(): { Host.Loc }
```
Obelisks within `RANGE`, nearest first. Empty when none or your position is unknown.

Example:
```luau
print(#Obelisk.stones())
```

## Obelisk.open

Definition:
```luau
function Obelisk.open(): boolean
```
Uses "Set Destination" on the nearest stone and waits for the list. True once open (or already open).

Example:
```luau
print(Obelisk.open())
```

## Obelisk.is_open

Definition:
```luau
function Obelisk.is_open(): boolean
```
Whether the list is open.

Example:
```luau
print(Obelisk.is_open())
```

## Obelisk.destinations

Definition:
```luau
function Obelisk.destinations(): { Destination }?
```
Rows of the open list, each with `name` and `row`. Nil when not open.

Example:
```luau
for _, d in ipairs(Obelisk.destinations() or {}) do
	print(d.name)
end
```

## Obelisk.select

Definition:
```luau
function Obelisk.select(level: Level): boolean
```
Clicks the row and waits for the list to close. False when the row is absent or the list stays open.

Example:
```luau
print(Obelisk.select(Obelisk.Level.Level19))
```

## Obelisk.close

Definition:
```luau
function Obelisk.close(): boolean
```
Closes the list via `Toplevel.close`. True once closed.

Example:
```luau
print(Obelisk.close())
```

## Obelisk.on_grid

Definition:
```luau
function Obelisk.on_grid(): boolean
```
Whether you stand strictly inside the four stones. False when fewer than four are in range.

Example:
```luau
print(Obelisk.on_grid())
```

## Obelisk.teleport

Definition:
```luau
function Obelisk.teleport(): boolean
```
Uses "Teleport to Destination" on the nearest stone, waits until the stones are active (they stop offering the option; walking sooner would cancel the click), then walks back to the grid centre if the click walked you off. True when you end on the grid or have already been teleported; false when fewer than four stones are in range or they didn't activate. The trip follows a few seconds later.

Example:
```luau
print(Obelisk.teleport())
```

## Obelisk.activate

Definition:
```luau
function Obelisk.activate(): boolean
```
The same with "Activate", for a random landing.

Example:
```luau
print(Obelisk.activate())
```
