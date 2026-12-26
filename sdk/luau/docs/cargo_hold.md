# CargoHold

A boat's cargo hold: the interface its "Open" shows (group 943, with the inventory beside it as group 944), and the hold object's "Deposit-held". Both are always picked from the right-click menu: the crew walking the deck and the boat bobbing at its berth move other models in front of the hold between the hover and the click, which otherwise set the sails or walk instead.

```luau
local CargoHold = require("@volcren/cargo_hold")
```

The hold keeps task cargo, repair kits, salvage and the like for the boat, whoever is aboard. The game sends its contents only while it's open, so every reading here except `find` and `deposit_held` needs `open` first, and returns nil otherwise. The used count shows at once but the capacity a moment later, so `is_open` waits for the capacity. Every item takes its own slot, kits included. A cargo crate offers a plain "Withdraw", which puts it in the player's hands; other items offer "Withdraw-All/1/5/10/X", and the inventory side "Deposit-All/1/5/10/X". A crate in hand goes back with the hold object's "Deposit-held", shown only while carrying one. The hold's own slots update a moment after the inventory's, so `deposit` returns only once both show the move, or a `count` read straight after it misses what was just put in. From the helm, the sails' "Set sails" can sit on top of the hold, which [Interact](interact.md) catches as a misclick and clicks again.

## Constants

Definition:
```luau
CargoHold.GROUP = 943
CargoHold.USED = 4
CargoHold.CAPACITY = 5
CargoHold.ITEMS = 10
CargoHold.INVENTORY_GROUP = 944
CargoHold.INVENTORY_ITEMS = 1
CargoHold.NOTICE_DISMISS = 8
CargoHold.NAME = "cargo hold"
CargoHold.OPEN_OPTION = "Open"
CargoHold.DEPOSIT_HELD_OPTION = "Deposit-held"
CargoHold.WITHDRAW = "Withdraw"
CargoHold.DEPOSIT = "Deposit"
CargoHold.DISMISS_OPTION = "Dismiss"
CargoHold.STEPS = { 10, 5, 1 }
CargoHold.WAIT_MS = 4000
CargoHold.WALK_MS = 12000
CargoHold.POLL_MS = 120
```
The interface pieces: the used and capacity counts, the hold's items, the inventory's items, and the notice's Dismiss button. Then the hold object's name (its kind varies by boat, as "Basic cargo hold") and options, the item options' stems, the amounts tried largest first when moving less than everything, and the waits.

## CargoHold.find

Definition:
```luau
function CargoHold.find(): Loc?
```
The hold of the boat the player is on or beside.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

local hold = CargoHold.find()
print(hold and hold.name)
```

## CargoHold.is_open

Definition:
```luau
function CargoHold.is_open(): boolean
```
Whether the hold's interface shows, with its capacity read.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.is_open())
```

## CargoHold.open

Definition:
```luau
function CargoHold.open(): boolean
```
Opens the hold, if it isn't already. It waits `WAIT_MS` after the player stops walking, up to `WALK_MS` in all, because crossing a large boat's deck to the hold took longer than `WAIT_MS` and the open was given up just before it happened.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

if CargoHold.open() then
	print(CargoHold.space())
end
```

## CargoHold.close

Definition:
```luau
function CargoHold.close(): boolean
```
Closes the hold.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

CargoHold.close()
```

## CargoHold.used

Definition:
```luau
function CargoHold.used(): number?
```
The slots taken. Nil while closed.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.used())
```

## CargoHold.capacity

Definition:
```luau
function CargoHold.capacity(): number?
```
The slots the hold has. Nil while closed.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.capacity())
```

## CargoHold.space

Definition:
```luau
function CargoHold.space(): number?
```
The free slots. Nil while closed.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.space())
```

## CargoHold.count

Definition:
```luau
function CargoHold.count(item: number): number?
```
How many of an item the hold has. Nil while closed.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.count(31964))
```

## CargoHold.withdraw

Definition:
```luau
function CargoHold.withdraw(item: number, amount: number?): boolean
```
Takes `amount` of an item out of the hold, or all of it, opening the hold first. An amount that fills the inventory with an item that doesn't stack is taken with Withdraw-All, which fills it and leaves the rest in the hold, rather than in steps of 10, 5 and 1. A crate goes into the player's hands, so take one at a time. It counts what it took by the hold's drop or the inventory's gain, whichever is larger, because crew salvaging can put more of the item into the hold at the same time.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.withdraw(31964, 2))
```

## CargoHold.dismiss_notice

Definition:
```luau
function CargoHold.dismiss_notice(): boolean
```
Dismisses the notice that crewmates can take what's deposited. Until an account dismisses it once (varbit 19123 turns 1), it covers the inventory side whenever the hold is open, and the items under it offer only "Cancel". True when the notice isn't showing.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

if CargoHold.open() then
	print(CargoHold.dismiss_notice())
end
```

## CargoHold.deposit

Definition:
```luau
function CargoHold.deposit(item: number, amount: number?): boolean
```
Puts `amount` of an item from the inventory into the hold, or all of it, opening the hold and dismissing the notice first.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.deposit(31964))
```

## CargoHold.deposit_held

Definition:
```luau
function CargoHold.deposit_held(): boolean
```
Puts the crate in the player's hands into the hold. True once clicked; the hands empty shortly after.

Example:
```luau
local CargoHold = require("@volcren/cargo_hold")

print(CargoHold.deposit_held())
```
