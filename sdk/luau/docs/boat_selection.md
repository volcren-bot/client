# BoatSelection

The boat list window (group 934, `sailing_boat_selection` in the cache). "Board" on a dock's gangplank opens it to board a boat, and "Recover-boat" on a port's shipwright opens it to bring a boat moored elsewhere to this port. Both show the boat boarded last under "Recent Boat" and every other boat under "Other Boats", numbered from 1 in slot order with the recent boat's slot skipped, so the number is a boat's place in that list and not its slot. Varbit 18553 (`sailing_boat_selection_type`) says which window it is: 3 for board, 5 for recover.

```luau
local BoatSelection = require("@volcren/boat_selection")
```

The rows are read from the interface. The recent boat shows no number, so its slot comes from varbit 18554 (`sailing_last_personal_boat_boarded`); another boat's slot is the one at its number among the slots, up to `SLOTS`, that hold a boat (a port other than 0) and aren't the recent boat's. A boat that can't be picked here has its row greyed (`0x9f9f9f`): when boarding, a boat moored at another port; when recovering, one already moored here. Each row expands, with "Expand", into its size, capacities, hull, facilities, health and cargo; expanding one collapses the other. Expanded rows can push the list past its view, so `board` and `recover` scroll to a boat whose button is out of view first.

Each boat's port is a varbit, 38 apart per slot from 19260 (`sailing_boat_1_port`); Deepfin Point is 26 and The Pandemonium 1. Recovering takes the cost from the coins straight away, with no confirmation, closes the window and leaves the shipwright's "All done!" dialogue open. Shipwrights have a different name at each port, so they're found by their "Recover-boat" option.

A `Boat` is `{ slot, name, location, recent, available, cost, expanded, visible, row, button }`: `slot` is the boat's number, `location` where it's moored (`"Deepfin Point"`), `recent` whether it's the recent boat, `available` whether its row isn't greyed, `cost` the coins recovering it takes (nil when boarding), `expanded` whether its details are shown, `visible` whether its button is inside the list's view, `row` the row to Expand or Collapse and `button` its Board or Recover button. A boat is given by name (a unique part of it is enough) or slot.

## Constants

Definition:
```luau
BoatSelection.GROUP = 934
BoatSelection.FRAME = 2
BoatSelection.TITLE_INDEX = 1
BoatSelection.CLOSE_INDEX = 11
BoatSelection.FRIEND = 8
BoatSelection.LIST = 19
BoatSelection.RECENT = 21
BoatSelection.MODE_VARBIT = 18553
BoatSelection.MODES = { [3] = "board", [5] = "recover" }
BoatSelection.LAST_BOAT_VARBIT = Sailing.BOAT_VARBIT
BoatSelection.PORT_VARBIT = 19260
BoatSelection.PORT_VARBIT_STRIDE = Sailing.SLOT_STRIDE
BoatSelection.UNAVAILABLE_COLOR = 0x9f9f9f
BoatSelection.SLOTS = 5
BoatSelection.GANGPLANK = "Gangplank"
BoatSelection.BOARD_OPTION = "Board"
BoatSelection.FRIEND_OPTION = "Board friend's boat"
BoatSelection.FRIEND_QUERY = "Enter name:"
BoatSelection.SHIPWRIGHT_OPTION = "Recover-boat"
BoatSelection.RECOVER_OPTION = "Recover"
BoatSelection.OPEN_TIMEOUT_MS = 8000
BoatSelection.BOARD_TIMEOUT_MS = 6000
BoatSelection.RECOVER_TIMEOUT_MS = 4000
BoatSelection.POLL_MS = 100
BoatSelection.MAX_SCROLLS = 12
```
The interface piece numbers, the varbits for the window's mode, the recent boat's slot and slot 1's port with the gap to the next slot's, the colour of a greyed row, the most boats an account holds, the object, NPC and button options, the prompt the friend's boat button opens, and the waits: for the window to open, for being aboard after a Board click, for the port to change after a Recover click, between looks, and the most scrolls `scroll_to` tries.

## BoatSelection.mode

Definition:
```luau
export type Mode = "board" | "recover"

function BoatSelection.mode(): Mode?
```
Which window is open. Nil when it isn't open, or open for something else.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

print(BoatSelection.mode())
```

## BoatSelection.is_open

Definition:
```luau
function BoatSelection.is_open(mode: Mode?): boolean
```
Whether the window is open as `mode`, or as either when `mode` is nil.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

print("recover open:", BoatSelection.is_open("recover"))
```

## BoatSelection.wait_open

Definition:
```luau
function BoatSelection.wait_open(mode: Mode?, timeout_ms: number?): boolean
```
Whether the window is open as `mode` (either when nil), polled for up to `timeout_ms` (8 seconds by default).

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

print(BoatSelection.wait_open("board", 2000))
```

## BoatSelection.title

Definition:
```luau
function BoatSelection.title(): string?
```
The window's title, `"Board Boat"` or `"Recover Boat"`. Nil when it isn't open.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

print(BoatSelection.title())
```

## BoatSelection.port

Definition:
```luau
function BoatSelection.port(slot: number): number?
```
The port the boat in `slot` is moored at, as the game numbers ports (26 for Deepfin Point, 1 for The Pandemonium), read with the window open or not. 0 for an empty slot.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

print(BoatSelection.port(1))
```

## BoatSelection.boats

Definition:
```luau
function BoatSelection.boats(): { Boat }?
```
Every boat shown: the recent boat first, then the others by slot. Empty slots are left out. Nil when the window isn't open.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

for _, b in ipairs(BoatSelection.boats() or {}) do
	print(b.slot, b.name, b.location, b.available, b.cost)
end
```

## BoatSelection.find

Definition:
```luau
function BoatSelection.find(boat: string | number): Boat?
```
The boat with slot `boat`, or named `boat`. Nil when there's none, the name matches more than one boat loosely, or the window isn't open.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

local b = BoatSelection.find("Adamant Tide")
print(b and b.slot)
```

## BoatSelection.recent

Definition:
```luau
function BoatSelection.recent(): Boat?
```
The boat boarded last. Nil when there's none or the window isn't open.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

local b = BoatSelection.recent()
print(b and b.name)
```

## BoatSelection.scroll_to

Definition:
```luau
function BoatSelection.scroll_to(boat: string | number): Boat?
```
Scrolls the list until `boat`'s button is inside the view, with the mouse wheel over the list. Nil when the boat isn't listed or the list stops moving before it shows.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

local b = BoatSelection.scroll_to(2)
print(b and b.visible)
```

## BoatSelection.board

Definition:
```luau
function BoatSelection.board(boat: (string | number)?): (boolean, string?)
```
Clicks Board on `boat` (the recent boat by default), scrolling to it first, and waits until the player is aboard. Needs the board window open, and fails without a click when the boat is moored at another port. `true` once aboard; otherwise `false` and why.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

if BoatSelection.open_board() then
	print(BoatSelection.board())
end
```

## BoatSelection.board_friend

Definition:
```luau
function BoatSelection.board_friend(name: string): (boolean, string?)
```
Clicks "Board friend's boat", which closes the window and asks for a name in the chatbox, types `name` and waits until the player is aboard. Needs the board window open. When the friend is offline or hides their status, the game says so in the chat and this fails once `BoatSelection.BOARD_TIMEOUT_MS` runs out. `true` once aboard; otherwise `false` and why.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

if BoatSelection.open_board() then
	print(BoatSelection.board_friend("Some Friend"))
end
```

## BoatSelection.recover

Definition:
```luau
function BoatSelection.recover(boat: string | number): (boolean, string?)
```
Clicks Recover on `boat`, scrolling to it first, which pays its `cost` in coins, and waits until its port changes. Needs the recover window open, and fails without a click when the boat is already moored here. `true` once the boat is moored here; otherwise `false` and why. What the game does when the coins are short hasn't been seen.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

if BoatSelection.open_recover() then
	print(BoatSelection.recover("Fine Clipper"))
end
```

## BoatSelection.close_button

Definition:
```luau
function BoatSelection.close_button(): Widget?
```
The window's close button. Nil when it isn't open.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

print(BoatSelection.close_button() ~= nil)
```

## BoatSelection.close

Definition:
```luau
function BoatSelection.close(key_probability: number?): boolean
```
Closes the window with Escape (with "Esc to close" on, at the chance `key_probability`, a biometric by default) or its close button. See `Toplevel.close`. `true` when it's closed, also if it wasn't open.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

print(BoatSelection.close())
```

## BoatSelection.nearest_gangplank

Definition:
```luau
function BoatSelection.nearest_gangplank(): Loc?
```
The closest gangplank in the scene that offers "Board". Nil when there's none.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

local g = BoatSelection.nearest_gangplank()
print(g and `{g.x}, {g.y}`)
```

## BoatSelection.nearest_shipwright

Definition:
```luau
function BoatSelection.nearest_shipwright(): Npc?
```
The closest NPC that offers "Recover-boat". Nil when there's none.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

local s = BoatSelection.nearest_shipwright()
print(s and s.name)
```

## BoatSelection.open_board

Definition:
```luau
function BoatSelection.open_board(gangplank: Loc?, walk: boolean?): (boolean, string?)
```
Opens the board window: closes any other main screen interface with Escape (the recover window too), then uses "Board" on `gangplank` (the nearest by default), walking closer first unless `walk` is false, and waits for the window. Fails while aboard. `true` when it is open, also if it already was; otherwise `false` and why.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

local ok, why = BoatSelection.open_board()
print(ok, why)
```

## BoatSelection.open_recover

Definition:
```luau
function BoatSelection.open_recover(shipwright: Npc?, walk: boolean?): (boolean, string?)
```
Opens the recover window: closes any other main screen interface with Escape (the board window too), then uses "Recover-boat" on `shipwright` (the nearest by default), walking closer first unless `walk` is false, and waits for the window. A shipwright asks for the bank PIN when it hasn't been entered since logging in; it's entered with `BankpinKeypad.enter`, and the window then opens by itself. Fails while aboard. `true` when it is open, also if it already was; otherwise `false` and why.

Example:
```luau
local BoatSelection = require("@volcren/boat_selection")

local ok, why = BoatSelection.open_recover()
print(ok, why)
```
