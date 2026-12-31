# Repair

Repairs broken Barrows and Moons gear from anywhere, and leaves the inventory and worn items as they were with the broken pieces fixed.

```luau
local Repair = require("@volcren/repair")
```

`Repair.run` goes to the nearest bank, packs, travels to the repair, comes back to that same bank and restores everything. What it needs to know about the account:

- **Where.** The house's repair stand when the House tab of the game's Account Settings panel lists one (`House.seen("armour_stand")`), because it is cheaper by half a percent per Smithing level. Otherwise, or when the house has no stand after all, the NPC with the shortest trip there and back.
- **What.** Every broken piece in the inventory, worn and in the bank, always with "Repair all items". A repaired bank piece goes back to the bank. Noted pieces are left alone. Barrows pieces held that are only worn down are part of the game's "all items", so they are paid for too.
- **Money.** Coins for everything at the NPC price when the account has that much, else what it has, plus `FARE_COINS` for fares on the way. An account that can't pay **stops the script** with an error starting with `Repair.NO_MONEY`, before anything is packed; if the game asks for more than was brought, only after everything is put back.
- **Room.** Items are only banked when the trip needs their slots: the kinds that fill the most slots first, never broken pieces, coins, a rune pouch or notes. When those alone leave too little room, it puts back what it banked and **stops the script** with an error starting with `Repair.NO_ROOM`.

What the trip used up comes from the bank again. When the bank has no more of it, the layout is restored without it, or with a lower charge of the same jewellery, and the log says so.

## Constants

Definition:
```luau
Repair.STAND = "Armour repair stand"
Repair.STAND_KIND = "armour_stand"
Repair.NPCS = { { name = "Bob", x = 3231, y = 3203, plane = 0 }, ... }
Repair.BROTHERS = { "ahrim's", ... }
Repair.BARROWS_COSTS = { { cost = 60000, words = { "helm", "hood", "coif" } }, ... }
Repair.WEAPON_COST = 100000
Repair.MOON_COST = 1500000
Repair.FARE_COINS = 10000
Repair.COINS = "Coins"
Repair.USE = "Use"
Repair.ANSWERS = { "Repair all", "Repair" }
Repair.REFUSALS = { "Cancel" }
Repair.NO_MONEY = "no money for gear repairs"
Repair.NO_ROOM = "no inventory space for gear repairs"
Repair.NEAR = 4
Repair.USE_NEAR = 2
Repair.ROOM_TRIES = 3
Repair.REPAIR_TRIES = 3
Repair.DIALOGUE_TIMEOUT_MS = 8000
Repair.REPAIRED_TIMEOUT_MS = 6000
Repair.POLL_MS = 100
```
- `NPCS`: the NPCs that repair both Barrows and Moons gear. The Squire at the Void Knights' Outpost, Aneirin in Prifddinas and the Blacksmith in Civitas illa Fortis also repair Barrows gear and aren't used.
- `BARROWS_COSTS`, `WEAPON_COST`, `MOON_COST`: an NPC's price for a fully broken piece, by words in its name. They only decide how many coins to bring; what is paid is the price in the dialogue.
- `USE_NEAR`: how close to walk before the piece is selected. With an item selected, tiles offer "Use" before "Walk here", so walking with one fails and loses the selection.
- `ANSWERS`, `REFUSALS`: how the dialogue options to take, in order of preference, and to back out with start.

## Repair.Piece

Definition:
```luau
export type Piece = { id: number, name: string, repaired: string, broken: boolean, cost: number }
```
`repaired` is the name once repaired, `broken` whether it is down to nothing, and `cost` the most an NPC asks for it.

## Repair.Repairer

Definition:
```luau
export type Repairer = { name: string, x: number, y: number, plane: number }
```

## Repair.piece

Definition:
```luau
function Repair.piece(id: number): Piece?
```
What an item is to a repair: a Barrows piece with a number in its name, or a broken Moons piece. Nil for anything else, a Barrows piece that was never used included.

Example:
```luau
local Repair = require("@volcren/repair")

local piece = Repair.piece(4920)
print(piece and piece.repaired) -- Guthan's platebody
```

## Repair.broken

Definition:
```luau
function Repair.broken(): { Piece }
```
The broken pieces in the inventory and worn, one entry each. Cheap enough to check between units of work to decide when to repair.

Example:
```luau
local Repair = require("@volcren/repair")

print(#Repair.broken())
```

## Repair.run

Definition:
```luau
function Repair.run(): (boolean, string?)
```
Repairs everything broken, as described above. Starts from any state `Handoff.settle` can settle. True when nothing is left broken and everything is back in place, also when there was nothing to repair; false and why otherwise. Whatever goes wrong at the repair, it still tries to go back and restore; a worn piece that is still broken can't be put on again, so it is left in the bank. Raises an error when there is no money or no room for it.

Example:
```luau
local Repair = require("@volcren/repair")

if #Repair.broken() > 0 then
	print(Repair.run())
end
```
