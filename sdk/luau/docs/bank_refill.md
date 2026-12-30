# BankRefill

Restores Hitpoints and Prayer from the bank's own food and potions, for bank trips that don't pass a pool. It eats and drinks with the bank open.

```luau
local BankRefill = require("@volcren/bank_refill")
```

What it uses is chosen by price, not by what the script fights with: the food or potion whose total cost for the missing levels is lowest, counting every bite as `BITE_COST` coins so it doesn't eat twenty shrimps. Anything that lowers another stat is never used. Between potions of the chosen kind it takes the one with the fewest doses, so leftovers from earlier trips go first.

The game ignores food clicked within three ticks of a potion, so each round eats first and then drinks.

Refill before withdrawing an [InventoryLayout](inventory_layout.md): the leftovers and, when the inventory is full, everything in it are only put back by the layout's withdrawal.

## Constants

Definition:
```luau
BankRefill.STATS = { "Hitpoints", "Prayer" }
BankRefill.OPTIONS = { Hitpoints = "Eat", Prayer = "Drink" }
BankRefill.MISSING_SHARE = 0.1
BankRefill.BITE_COST = 150
BankRefill.UNPRICED_PER_POINT = 50
BankRefill.CONSUME_MS = 1800
BankRefill.RISE_TIMEOUT_MS = 1800
BankRefill.MAX_TRIES = 3
BankRefill.POLL_MS = 50
```
A stat needs a refill once `MISSING_SHARE` of its level is gone. Items without a price count as `UNPRICED_PER_POINT` coins for each level they restore.

## BankRefill.needed

Definition:
```luau
function BankRefill.needed(): { Stat }
```
The stats short enough to refill, `"Hitpoints"` before `"Prayer"`; empty when both are fine or can't be read. Works with the bank closed.

Example:
```luau
local BankRefill = require("@volcren/bank_refill")

print(table.concat(BankRefill.needed(), ", "))
```

## BankRefill.refill

Definition:
```luau
function BankRefill.refill(items: { number }?): (boolean, string?)
```
With the bank open, withdraws, eats and drinks until nothing is needed. With `items`, it only uses those item ids and their other doses, for a script that has to leave the rest of the bank's supplies alone. True once it isn't; false and why when the bank has nothing suitable or nothing was restored.

Example:
```luau
local Bankmain = require("@volcren/bankmain")
local BankRefill = require("@volcren/bank_refill")

if Bankmain.open() then
	print(BankRefill.refill())
end
```
