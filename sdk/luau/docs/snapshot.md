# Snapshot

The inventory, rune pouch and worn items at one moment, to put back after an errand that needs the slots, such as [Repair](repair.md) and [Recharge](recharge.md).

```luau
local Snapshot = require("@volcren/snapshot")
```

## Snapshot.Snapshot

Definition:
```luau
export type Snapshot = { inventory: InventoryLayout.Layout, equipment: EquipmentLayout.Layout }
```

## Snapshot.Changed

Definition:
```luau
export type Changed = { [number]: { id: number, count: number } }
```
Items that became another item during the errand: by old id, the new id and how many.

## Constants

Definition:
```luau
Snapshot.COINS = "Coins"
```

## Snapshot.take

Definition:
```luau
function Snapshot.take(name: string): Snapshot?
```
What is held and worn now. Nil when it can't be read. `name` names the layouts in the log.

Example:
```luau
local Snapshot = require("@volcren/snapshot")

local before = Snapshot.take("Before the errand")
```

## Snapshot.make_room

Definition:
```luau
function Snapshot.make_room(needed: number, keeps: (id: number) -> boolean)
```
Deposits items at the open bank until `needed` slots are free, the kinds that fill the most slots first. Never deposits coins, a rune pouch, notes or what `keeps` says yes to, so check `Inventory.free_slots` afterwards.

Example:
```luau
local Snapshot = require("@volcren/snapshot")

Snapshot.make_room(4, function(id)
	return id == 4151
end)
```

## Snapshot.swap

Definition:
```luau
function Snapshot.swap(snapshot: Snapshot, changed: Changed)
```
Replaces changed items in the snapshot, worn ones first, so `restore` looks for the new ones. Uses up the counts in `changed`.

Example:
```luau
local Snapshot = require("@volcren/snapshot")

local before = Snapshot.take("Before the errand")
if before then
	Snapshot.swap(before, { [4920] = { id = 4728, count = 1 } })
end
```

## Snapshot.restore

Definition:
```luau
function Snapshot.restore(snapshot: Snapshot): string?
```
Opens the nearest bank and puts everything back in its slot, worn items first. Nil when that worked, otherwise why not. What was used up and isn't in the bank is left out, or taken with a lower charge of the same jewellery, and the log says so.

Example:
```luau
local Snapshot = require("@volcren/snapshot")

local before = Snapshot.take("Before the errand")
if before then
	print(Snapshot.restore(before))
end
```
