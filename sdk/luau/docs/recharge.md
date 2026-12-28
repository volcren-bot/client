# Recharge

Recharges held and worn items at the nearest bank, and leaves the inventory and worn items as they were.

```luau
local Recharge = require("@volcren/recharge")
```

The bank does the charging. Its "Configure-Charges" option stores how many charges an item should have on withdrawal, and withdrawing it then charges it up to that number from the materials in the bank. The game marks the items that have the option with a cache param (`PARAM`), so new ones work without a change here, whether or not they can be uncharged again.

- **The setting stays.** The bank keeps the number after a recharge, per kind of item, so every later withdrawal of that item tops it up too. Setting it to 0 in the bank turns that off; it never takes charges out.
- **Fully uncharged items** don't have the option. They get one charge by hand first, from `STARTERS`, which turns them into the charged item. Only the materials in the bank and inventory count, not those in a rune pouch.
- **Supplies.** When the bank has too few, the item is charged as far as they go. If that leaves it under `below`, or an uncharged item can't be started, everything is put back and the script **stops** with an error starting with `Recharge.NO_SUPPLIES`.
- **Room.** Slots are only needed to take off worn items and to start uncharged ones. When they can't be freed, everything is put back and the script **stops** with an error starting with `Recharge.NO_ROOM`.
- **Materials can be lost.** Some items, such as crystal gear and Arclight, never give them back, and an uncharged Trident of the Seas doesn't refund its coins. Set `Recharge.items` to charge only what the script uses.

- **Blowpipe darts.** The bank only fills the scales, so darts are loaded by hand: the kind already in the blowpipe, up to `to`, from the bank. Few darts make the blowpipe low like few scales do. One without darts, a fully uncharged one included, gets the best kind of which the bank has at least `below`, or else the best kind it has at all.

Not covered: items the bank can't charge, such as the Scythe of Vitur, Iban's staff, the abyssal tentacle and Kharedst's memoirs.

## Settings

Definition:
```luau
Recharge.below = 250
Recharge.to = 2500
Recharge.items = nil :: { number | string }?
Recharge.SKIPPED = { "Amulet of blood fury" }
```
- `below`: an item is low under this many charges (or darts in a blowpipe), or under its maximum when that is less.
- `to`: how many charges to give it, at most its maximum.
- `items`: the only items to look at, by id or name; list the uncharged name too. Nil looks at everything held and worn that can be charged.
- `SKIPPED`: never charged, because one charge uses up an expensive item.

Example:
```luau
local Recharge = require("@volcren/recharge")

Recharge.below, Recharge.to = 500, 5000
Recharge.items = { "Sanguinesti staff", "Sanguinesti staff (uncharged)" }
```

## Constants

Definition:
```luau
Recharge.PARAM = 2257
Recharge.CHECK = "Check"
Recharge.MOST_DARTS = 16383
Recharge.DARTS = { "Dragon dart", ... }
Recharge.CONFIGURE = "Configure-Charges"
Recharge.QUERY = "How many"
Recharge.CHARGED_MESSAGE = "The banker charges your"
Recharge.SHORT_MESSAGE = "did not have enough resources to charge"
Recharge.NO_SUPPLIES = "no supplies to recharge"
Recharge.NO_ROOM = "no inventory space to recharge"
Recharge.UNCHARGED = { "^uncharged ", ... }
Recharge.STARTERS = { { item = "uncharged toxic trident", materials = { ... } }, ... }
Recharge.CHECK_TIMEOUT_MS = 3000
Recharge.QUERY_TIMEOUT_MS = 5000
Recharge.CHARGE_TIMEOUT_MS = 8000
Recharge.POLL_MS = 100
```
- `DARTS`: the kinds a blowpipe takes, best first.
- `UNCHARGED`: patterns for the lowercase names of uncharged items.
- `STARTERS`: what one charge by hand takes, by a part of the lowercase name. An item can have several; the first the account can pay for is used. The tridents, Sanguinesti staff, Eye of Ayak (tears), Tome of Water, blowpipe and Warped sceptre have run on the client; the others are from the game's wiki.

## Recharge.Darts

Definition:
```luau
export type Darts = { name: string?, count: number }
```
`name` is nil when there are none.

## Recharge.Piece

Definition:
```luau
export type Piece = { id: number, name: string, worn: boolean, charges: number, darts: Darts? }
```
`darts` is what a blowpipe is loaded with, nil for anything else.

## Recharge.Material

Definition:
```luau
export type Material = { name: string, count: number }
```

## Recharge.Starter

Definition:
```luau
export type Starter = { item: string, materials: { Material }, option: string? }
```
`option` is the item's own option that charges it; without one, the first material is used on the item.

## Recharge.chargeable

Definition:
```luau
function Recharge.chargeable(id: number): boolean
```
Whether the bank can charge the item. False for its uncharged form.

Example:
```luau
local Recharge = require("@volcren/recharge")

print(Recharge.chargeable(22323))
```

## Recharge.starters

Definition:
```luau
function Recharge.starters(id: number): { Starter }
```
The ways to give an uncharged item its first charge. Empty for anything else.

Example:
```luau
local Recharge = require("@volcren/recharge")

print(#Recharge.starters(11908))
```

## Recharge.parse

Definition:
```luau
function Recharge.parse(text: string): number?
```
The charges a "Check" message tells, a blowpipe's or helm's scales included. Nil when it tells none.

Example:
```luau
local Recharge = require("@volcren/recharge")

print(Recharge.parse("Your Trident of the Swamp has 2,036 charges.")) -- 2036
```

## Recharge.darts

Definition:
```luau
function Recharge.darts(text: string): Darts?
```
The darts a blowpipe's "Check" message tells. Nil when the message is about something else.

Example:
```luau
local Recharge = require("@volcren/recharge")

local darts = Recharge.darts("Darts: Amethyst dart x 4,621. Scales: 4,704 (28.7%).")
print(darts and darts.name, darts and darts.count) -- Amethyst dart 4621
```

## Recharge.charges

Definition:
```luau
function Recharge.charges(slot: number, worn: boolean?): (number?, Darts?)
```
Clicks "Check" on an inventory slot, or a worn one, and reads the answer: the charges, and the darts in a blowpipe. Nil when the item has no such option or the answer has no number. The bank must be closed.

Example:
```luau
local Recharge = require("@volcren/recharge")
local Wornitems = require("@volcren/wornitems")

print(Recharge.charges(Wornitems.WEAPON, true))
```

## Recharge.low

Definition:
```luau
function Recharge.low(): { Piece }
```
The held and worn items with fewer than `below` charges or darts, one entry each. Closes an open interface and clicks "Check" on every charged item it looks at, so call it every few minutes at most.

Example:
```luau
local Recharge = require("@volcren/recharge")

print(#Recharge.low())
```

## Recharge.run

Definition:
```luau
function Recharge.run(low: { Piece }?): (boolean, string?)
```
Recharges `low`, or what `Recharge.low` finds, as described above. Starts from any state `Handoff.settle` can settle and ends at the bank. True when everything is charged and back in place, also when nothing was low; false and why otherwise. Raises an error when there are no supplies or no room.

Example:
```luau
local Recharge = require("@volcren/recharge")

print(Recharge.run())
```
