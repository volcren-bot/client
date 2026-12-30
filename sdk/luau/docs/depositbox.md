# Depositbox

The bank deposit box (group 192): your 28 inventory slots, 11 worn slots, buttons that deposit the inventory, worn items or looting bag, and quantity buttons that set what one slot click deposits.

```luau
local DepositBox = require("@volcren/depositbox")
```

## Constants

Definition:
```luau
DepositBox.GROUP = 192
DepositBox.LOCK_SETTINGS_GROUP = 906
DepositBox.OBJECT_NAME = "Bank deposit box"
DepositBox.DEPOSIT_BUTTONS = { WORN = 30, INVENTORY = 31, LOOT = 32 }
DepositBox.QUANTITY_BUTTONS = { ONE = 35, FIVE = 36, TEN = 37, CUSTOM = 38, ALL = 39 }
DepositBox.QUANTITY_ALL = 0
DepositBox.QUANTITY_ALL_BUT_ONE = -1
DepositBox.EMPTY = "Empty"
DepositBox.CONTAINERS = { "Log basket", "Open log basket", "Seed box", "Open seed box", "Gem bag", "Open gem bag", "Plank sack", "Herb sack", "Open herb sack", "Coal bag", "Open coal bag", "Fish barrel", "Open fish barrel", "Fish sack barrel", "Open fish sack barrel" }
```
The group, the deposit box object name, and the button children. Any quantity of 0 or less deposits all, `QUANTITY_ALL_BUT_ONE` included. `CONTAINERS` are the items that hold other items, open and closed, which `empty` empties with the `EMPTY` option.

## DepositBox.items

Definition:
```luau
DepositBox.items: Inv
```
The inventory as the box shows it (container 93, 28 slots); every [Inv](inv.md) function works on it.

Example:
```luau
print(DepositBox.items.indices_of("Logs"))
```

## DepositBox.equipment

Definition:
```luau
DepositBox.equipment: Inv
```
Worn items as the box shows them (container 94, 14 slots, 11 shown); an [Inv](inv.md).

Example:
```luau
print(DepositBox.equipment.items())
```

## DepositBox.is_open

Definition:
```luau
function DepositBox.is_open(): boolean
```
Whether the box is open (group open and its title contains "deposit").

Example:
```luau
print(DepositBox.is_open())
```

## DepositBox.title

Definition:
```luau
function DepositBox.title(): string?
```
The box's title text, `nil` when it isn't loaded.

Example:
```luau
print(DepositBox.title())
```

## DepositBox.wait_open

Definition:
```luau
function DepositBox.wait_open(timeout_ms: number?): boolean
```
Waits up to `timeout_ms` (3000 by default) for the box to open.

Example:
```luau
DepositBox.wait_open()
```

## DepositBox.bounds

Definition:
```luau
function DepositBox.bounds(): Box?
```
The box's panel.

Example:
```luau
print(DepositBox.bounds())
```

## DepositBox.slots_area

Definition:
```luau
function DepositBox.slots_area(): Box?
```
The inventory slot grid.

Example:
```luau
print(DepositBox.slots_area())
```

## DepositBox.find_item_boundaries

Definition:
```luau
function DepositBox.find_item_boundaries(): { Box }?
```
The boxes of occupied inventory slots, in slot order.

Example:
```luau
print(#(DepositBox.find_item_boundaries() or {}))
```

## DepositBox.quantity_of

Definition:
```luau
function DepositBox.quantity_of(amount: number): Quantity
```
The button for an amount: 1, 5, 10 have their own, 0 or less is `"ALL"`, the rest `"CUSTOM"`.

Example:
```luau
print(DepositBox.quantity_of(5)) -- FIVE
```

## DepositBox.quantity_selected

Definition:
```luau
function DepositBox.quantity_selected(quantity: Quantity): boolean
```
Whether the quantity button is lit (the current default).

Example:
```luau
print(DepositBox.quantity_selected("ALL"))
```

## DepositBox.select_quantity

Definition:
```luau
function DepositBox.select_quantity(quantity: Quantity): boolean
```
Clicks the quantity button unless lit, and waits up to 1800 ms for it to light.

Example:
```luau
DepositBox.select_quantity("TEN")
```

## DepositBox.select_quantity_async

Definition:
```luau
function DepositBox.select_quantity_async(quantity: Quantity, force: boolean?): boolean
```
Queues the click as async input and returns at once. `true` if already lit or queued, `false` if the button is missing. `force` clicks even when lit, for when an earlier queued click will change it.

Example:
```luau
DepositBox.select_quantity_async("ALL")
```

## DepositBox.click_button

Definition:
```luau
function DepositBox.click_button(button: DepositButton): boolean
```
Clicks `"WORN"`, `"INVENTORY"` or `"LOOT"` (empty containers). `false` when the box isn't open.

Example:
```luau
DepositBox.click_button("INVENTORY")
```

## DepositBox.menu_is_open

Definition:
```luau
function DepositBox.menu_is_open(): boolean
```
Whether the box's own menu ("Show menu", top left) is open. It hides the slots and buttons while it is.

Example:
```luau
print(DepositBox.menu_is_open())
```

## DepositBox.set_menu_open

Definition:
```luau
function DepositBox.set_menu_open(open: boolean, timeout_ms: number?): boolean
```
Opens or closes that menu; `true` when it ends up as asked.

Example:
```luau
DepositBox.set_menu_open(false)
```

## DepositBox.worn_button_shown

Definition:
```luau
function DepositBox.worn_button_shown(): boolean?
```
Whether the "Deposit worn items" button is switched on in the menu, readable with the box closed; `nil` when unreadable. While it is off, `deposit_equipment` returns `false`.

Example:
```luau
print(DepositBox.worn_button_shown())
```

## DepositBox.set_worn_button

Definition:
```luau
function DepositBox.set_worn_button(visible: boolean, timeout_ms: number?): boolean
```
Switches that button on or off through the menu, and closes the menu again unless it was open already.

Example:
```luau
if DepositBox.set_worn_button(true) then
	DepositBox.deposit_equipment()
end
```

## DepositBox.lock_settings_is_open

Definition:
```luau
function DepositBox.lock_settings_is_open(): boolean
```
Whether the "Lock Inventory Slots" window (`LOCK_SETTINGS_GROUP`) is open. It covers the box, and `is_open` stays `true` behind it.

Example:
```luau
print(DepositBox.lock_settings_is_open())
```

## DepositBox.open_lock_settings

Definition:
```luau
function DepositBox.open_lock_settings(timeout_ms: number?): boolean
```
Opens that window from the box's lock button.

Example:
```luau
DepositBox.open_lock_settings()
```

## DepositBox.close_lock_settings

Definition:
```luau
function DepositBox.close_lock_settings(timeout_ms: number?): boolean
```
Closes it with "Done"; `true` at once when it isn't open.

Example:
```luau
DepositBox.close_lock_settings()
```

## DepositBox.set_locks_ignored

Definition:
```luau
function DepositBox.set_locks_ignored(ignored: boolean, timeout_ms: number?): boolean
```
Turns slot locks off (`true`) or on (`false`) and waits for [Inventory.locks_ignored](inventory.md#inventorylocks_ignored) to follow. Uses the lock button's right-click option, or the checkbox when the lock settings window is open. Slots keep their locks while they are ignored.

Example:
```luau
DepositBox.set_locks_ignored(false)
```

## DepositBox.set_lock_options

Definition:
```luau
function DepositBox.set_lock_options(visible: boolean, timeout_ms: number?): boolean
```
Switches "Show right-click options", which puts `Lock-slot` / `Unlock-slot` in the slots' menus ([Inventory.lock_options_shown](inventory.md#inventorylock_options_shown)). Goes through the lock settings window and closes it again unless it was open already.

Example:
```luau
DepositBox.set_lock_options(true)
```

## DepositBox.enable_slot_locks

Definition:
```luau
function DepositBox.enable_slot_locks(): boolean
```
Turns on both settings `lock_slot` needs: locks not ignored, and the right-click options shown. Clicks nothing when they already are. These are the player's own settings and stay on afterwards.

Example:
```luau
if DepositBox.enable_slot_locks() then
	DepositBox.lock_slot(0, true)
end
```

## DepositBox.lock_slot

Definition:
```luau
function DepositBox.lock_slot(slot: number, locked: boolean): boolean
```
Locks or unlocks an inventory slot from the box (`Lock-slot` / `Unlock-slot` in the slot's menu) and waits for [Inventory.locked_slots](inventory.md#inventorylocked_slots) to show it. `true` at once when the slot is already in that state. The option is missing, and this returns `false`, unless both settings `enable_slot_locks` turns on are on. "Deposit inventory" then leaves the slot alone.

Example:
```luau
local Inventory = require("@volcren/inventory")

local bag = Inventory.index_of("Open gem bag")
if bag then
	DepositBox.lock_slot(bag, true)
end
DepositBox.deposit_inventory()
```

## DepositBox.deposit_inventory

Definition:
```luau
function DepositBox.deposit_inventory(): boolean
```
Clicks "Deposit inventory".

Example:
```luau
DepositBox.deposit_inventory()
```

## DepositBox.deposit_loot_bag

Definition:
```luau
function DepositBox.deposit_loot_bag(): boolean
```
Clicks "Empty containers", depositing the looting bag.

Example:
```luau
DepositBox.deposit_loot_bag()
```

## DepositBox.deposit_equipment

Definition:
```luau
function DepositBox.deposit_equipment(): boolean
```
Clicks "Deposit worn items".

Example:
```luau
DepositBox.deposit_equipment()
```

## DepositBox.close

Definition:
```luau
function DepositBox.close(key_probability: number?, timeout_ms: number?): boolean
```
Closes the box via `Toplevel.close`: Escape with chance `key_probability` (default the Escape biometric; 1 always, 0 never), else the close button. `timeout_ms` per try, 1800 by default.

Example:
```luau
DepositBox.close(0)
```

## DepositBox.deposit

Definition:
```luau
function DepositBox.deposit(item: Item, quantity: number?, use_quantity_buttons: boolean?): boolean
```
Deposits `quantity` (all when `nil` or 0 or less) of `item` from a random one of its slots. With `use_quantity_buttons` (default) it sets the quantity button then clicks; otherwise it uses the slot menu (`Deposit-N`, `Deposit-All`, or `Deposit-X` and types the amount). A typed amount is checked against the inventory, because keystrokes can be lost when the client window isn't focused: whatever didn't deposit is then deposited in steps of 10, 5 and 1 with no typing. `false` when none is held or a step fails.

Example:
```luau
DepositBox.deposit("Lobster")
```

## DepositBox.deposit_array

Definition:
```luau
function DepositBox.deposit_array(entries: { Entry }, use_quantity_buttons: boolean?): boolean
```
Deposits each entry (an item or `{ item, quantity }`), continuing past failures. `true` only if all succeeded.

Example:
```luau
DepositBox.deposit_array({ "Lobster", { item = "Swordfish", quantity = 5 } })
```

## DepositBox.deposit_different

Definition:
```luau
function DepositBox.deposit_different(keep: Item | { Item }, use_quantity_buttons: boolean?): boolean
```
Deposits all of every item kind not in `keep`, stopping at the first failure. `true` when nothing else remains to deposit.

Example:
```luau
DepositBox.deposit_different({ "Abyssal whip", "Bandos chestplate" })
```

## DepositBox.hover

Definition:
```luau
function DepositBox.hover(loc: Loc?, walk: boolean?): boolean
```
Hovers `loc` or the nearest deposit box, walking close first unless `walk` is false.

Example:
```luau
DepositBox.hover()
```

## DepositBox.open

Definition:
```luau
function DepositBox.open(loc: Loc?, walk: boolean?): boolean
```
Clears other interfaces with Escape, then uses "Deposit" on `loc` or the nearest box (walking unless `walk` is false) and waits up to 3 seconds. If a menu opened instead, picks "Deposit" when the hover text names a deposit box.

Example:
```luau
DepositBox.open()
```

## DepositBox.empty

Definition:
```luau
function DepositBox.empty(containers: { Item }?): boolean
```
With the deposit box open, picks `EMPTY` on every inventory item in `containers` (`CONTAINERS` by default), which empties it straight into the bank. A container the deposit box offers no `EMPTY` for is passed over with a log line. False when the box isn't open or any container couldn't be emptied.

Example:
```luau
local DepositBox = require("@volcren/depositbox")

if DepositBox.open() then
	DepositBox.empty()
end
```
