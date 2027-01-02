# ListMenu

The generic lists the game reuses for many travel menus: group 187 (the older numbered `menu`) and group 947 (`menu_new`). Which of the two shows depends on what opened it, so a menu reads whichever is open and tells its own list from the others by the title. Rows read `K: Name`, where `K` is the key that picks the row; locked rows are grey but still clickable, so `available` comes from the colour. [Minecart](minecart.md), [Mounted](mounted.md), [Obelisk](obelisk.md) and [Spirittree](spirittree.md) are built on this; use those for their lists.

```luau
local ListMenu = require("@volcren/list_menu")
```

## Constants

Definition:
```luau
ListMenu.LISTS = {
	{ group = 187, title = 0, title_index = 1, list = 3, close = 4 },
	{ group = 947, title = 3, title_index = 3, list = 9, close = 3, close_index = 4 },
}
ListMenu.LOCKED_COLOUR = "5f5f5f"
ListMenu.POLL_MS = 50
```
- `LISTS`: each layout's group and children. `close_index` picks the close button among `close`'s children; without one `close` is the button.
- `LOCKED_COLOUR`: colour tag of a locked row.
- `POLL_MS`: poll rate while waiting for the list to close.

## ListMenu.Destination

Definition:
```luau
export type Destination = { key: string, name: string, available: boolean, row: Widget }
```
One row: its key, its name without tags, whether it is unlocked, and the widget to click.

## ListMenu.Menu

Definition:
```luau
export type Menu = {
	is_open: () -> boolean,
	destinations: () -> { Destination }?,
	names: (available_only: boolean?) -> { string }?,
	find: (name: string) -> Destination?,
	close_button: () -> Widget?,
	close: (key_probability: number?) -> boolean,
}
```
- `is_open`: whether either list is open with the menu's title.
- `destinations`: the rows top to bottom, without the cancel row. Nil when not open.
- `names`: their names; with `available_only`, only the unlocked ones.
- `find`: the row called `name`, matched like `Widgets.find_by_name`.
- `close_button`: nil when not open.
- `close`: `Toplevel.close`, with Escape at `key_probability` (nil or 0 uses the biometric). True when not open.

## ListMenu.new

Definition:
```luau
function ListMenu.new(titled: ((title: string) -> boolean)?, cancel: string?): Menu
```
A menu whose list has a title that `titled` accepts; without `titled` any title counts. `cancel` is the text of the row that cancels, left out of the destinations.

Example:
```luau
local menu = ListMenu.new(function(title)
	return title == "Spirit Tree Locations"
end, "Cancel")

print(table.concat(menu.names(true) or {}, ", "))
```

## ListMenu.key_code

Definition:
```luau
function ListMenu.key_code(d: Destination): number?
```
The key code of `d.key` (digits and capital letters are their own codes), nil for anything else.

## ListMenu.click

Definition:
```luau
function ListMenu.click(menu: Menu, d: Destination, timeout_ms: number): boolean
```
Clicks the row and waits for the list to close. Doesn't look at `available`.

Example:
```luau
local d = menu.find("Hosidius")
print(d ~= nil and ListMenu.click(menu, d, 3000))
```

## ListMenu.Choice

Definition:
```luau
export type Choice = { tag: string, key_chance: number, key_probability: number?, timeout_ms: number }
```
How `ListMenu.select` picks: `tag` names the module in the log, `key_chance` is the centre of the biometric for using the key, `key_probability` replaces that biometric when above 0, and `timeout_ms` is how long the list may take to close.

## ListMenu.select

Definition:
```luau
function ListMenu.select(menu: Menu, name: string, choice: Choice): string?
```
Presses the row's key or clicks the row; a key that leaves the list open is followed by a click. Returns "key" or "click", or nil when the row is missing or locked (nothing pressed) or the list stayed open. Doesn't wait for the trip.

Example:
```luau
print(ListMenu.select(menu, "Hosidius", { tag = "Travel", key_chance = 0.5, timeout_ms = 4000 }))
```
