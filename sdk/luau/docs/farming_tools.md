# FarmingTools

The tool leprechaun's storage (group 125, "Exchange" on a Tool Leprechaun) and the inventory side panel that opens with it (group 126). The same storage is shared by every leprechaun.

Each tool has a fixed cell on both sides, so tools are named by cell rather than by item: the secateurs cell may hold magic secateurs and the watering can cell Gricoller's can. `Stored.id` says which one it is. An empty cell still shows its item, with a quantity of 0.

The stored counts change before the side panel redraws, so `carried` can be stale for about a tick after a withdrawal or a deposit; read the inventory instead when it matters.

```luau
local FarmingTools = require("@volcren/farming_tools")
```

## Constants

Definition:
```luau
FarmingTools.GROUP = 125
FarmingTools.SIDE_GROUP = 126
FarmingTools.FRAME = 1
FarmingTools.DEPOSIT_INVENTORY = 20
FarmingTools.NPC = "Tool Leprechaun"
FarmingTools.OPTION = "Exchange"
FarmingTools.CLOSE_OPTION = "Close"
FarmingTools.DEPOSIT_OPTION = "Deposit inventory"
FarmingTools.NOTE_OPTION = "Banknotes"
FarmingTools.QUERY = "Enter amount"
FarmingTools.OPEN_TIMEOUT_MS = 6000
FarmingTools.TIMEOUT_MS = 2500
FarmingTools.POLL_MS = 50
FarmingTools.BARBARIAN_PLANTING_VARBIT = 9609
FarmingTools.BARBARIAN_PLANTING_DONE = 3
```
Widget ids (the frame with the close button, the Deposit inventory button), the NPC and the options used, the Remove-X/Store-X question, and the wait/poll times. Opening waits longer because it includes the walk.

`BARBARIAN_PLANTING_VARBIT` follows the planting part of Barbarian Training: 1 once Otto gives the task, 2 once a seed was planted by hand, `BARBARIAN_PLANTING_DONE` once reported back to him.

## FarmingTools.TOOLS

Definition:
```luau
FarmingTools.TOOLS = { "rake", "dibber", "spade", ... }
```
Every `Tool`, in the order the interface shows them.

## FarmingTools.SLOTS

Definition:
```luau
FarmingTools.SLOTS = { rake = { stored = 8, carried = 1, single = false }, ... }
```
Each tool's child in `GROUP` and in `SIDE_GROUP`. `single` marks the two that hold one item and offer plain "Remove" and "Store": the watering can and the bottomless bucket.

## Types

Definition:
```luau
export type Tool = "rake" | "dibber" | "spade" | "secateurs" | "watering can" | "trowel" | "plant cure" | "bottomless bucket" | "bucket" | "compost" | "supercompost" | "ultracompost"
export type Amount = number | "All"
export type Stored = { tool: Tool, id: number, quantity: number, capacity: number }
```

## FarmingTools.can_plant_by_hand

Definition:
```luau
function FarmingTools.can_plant_by_hand(): boolean
```
Whether the account finished the planting part of Barbarian Training, so it can plant seeds without a seed dibber. Works with the storage closed. False when the varbit can't be read, as when logged out. This covers the Tithe Farm too, but My Arm's Big Adventure needs a dibber anyway.

Example:
```luau
if not FarmingTools.can_plant_by_hand() and FarmingTools.open() then
	FarmingTools.withdraw("dibber", 1)
end
```

## FarmingTools.is_open

Definition:
```luau
function FarmingTools.is_open(): boolean
```
Whether the storage is open.

## FarmingTools.stored

Definition:
```luau
function FarmingTools.stored(tool: Tool): Stored?
```
One tool's item id, quantity and capacity. Nil while the storage is closed or not drawn yet.

## FarmingTools.items

Definition:
```luau
function FarmingTools.items(): { Stored }?
```
Every tool's `stored`, empty cells included. Nil while the storage is closed or not drawn yet.

Example:
```luau
if FarmingTools.open() then
	for _, stored in ipairs(FarmingTools.items() or {}) do
		print(stored.tool, stored.quantity, stored.capacity)
	end
end
```

## FarmingTools.quantity

Definition:
```luau
function FarmingTools.quantity(tool: Tool): number?
```
How many are stored; nil while the storage is closed.

## FarmingTools.carried

Definition:
```luau
function FarmingTools.carried(tool: Tool): number?
```
How many the side panel says the inventory holds, banknotes included. Nil while the storage is closed.

## FarmingTools.open

Definition:
```luau
function FarmingTools.open(npc: Npc?): boolean
```
Uses "Exchange" on `npc`, or on the nearest Tool Leprechaun, and waits for the storage to be drawn. True at once when it is already open, false with no leprechaun in the scene. It doesn't travel to a patch.

## FarmingTools.close

Definition:
```luau
function FarmingTools.close(): boolean
```
Closes the storage via `Toplevel.close`. True once closed, also if it wasn't open.

## FarmingTools.withdraw

Definition:
```luau
function FarmingTools.withdraw(tool: Tool, amount: Amount): boolean
```
With the storage open, takes 1, 5, `"All"` or any other amount (typed into Remove-X) as items; `amount` is ignored for `single` tools. True once the storage holds less, which may be fewer than asked when the inventory fills up. False when none is stored or the inventory is full.

Example:
```luau
if FarmingTools.open() then
	FarmingTools.withdraw("ultracompost", 1)
	FarmingTools.close()
end
```

## FarmingTools.withdraw_noted

Definition:
```luau
function FarmingTools.withdraw_noted(tool: Tool): boolean
```
Takes everything stored of a tool as banknotes: the game's "Banknotes" option asks for no amount. False for `single` tools, when none is stored or when the inventory is full.

## FarmingTools.store

Definition:
```luau
function FarmingTools.store(tool: Tool, amount: Amount): boolean
```
With the storage open, puts away 1, 5, `"All"` or any other amount (Store-X), banknotes included; `amount` is ignored for `single` tools. True once the storage holds more. False when the side panel shows none carried.

## FarmingTools.deposit_inventory

Definition:
```luau
function FarmingTools.deposit_inventory(): boolean
```
Presses Deposit inventory, which puts away every farming tool, bucket and compost carried, banknotes included, and leaves other items. True once the storage holds more; false when nothing could be put away.
