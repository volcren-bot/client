# Minimenu

The menu that shows what a click does: the up-text line when hovering ("Talk-to Man") and the full right-click list.

```luau
local Minimenu = require("@volcren/minimenu")
```

A line has an `option` ("Talk-to") and a `target` ("Man"). A `Target` argument is either text that must appear in the line's target (case-insensitive) or a function `(MenuEntry) -> boolean`. Submenu `level` counts from the menu: 0 is the menu, 1 the submenu opened from it, and so on.

## Constants

Definition:
```luau
Minimenu.MARGIN = 40
Minimenu.CLICK_TIMEOUT = 600
Minimenu.SUBMENU_TIMEOUT = 600
Minimenu.CLOSE_ATTEMPTS = 3
Minimenu.EDIT_TIMEOUT = 600
Minimenu.SAVE_TIMEOUT = 2000
Minimenu.SHIFT_MS = { 60, 140 }
Minimenu.CONTROL_MS = { 70, 150 }
```
- `MARGIN`: interface units `Minimenu.close` keeps the mouse away from the menu.
- `CLICK_TIMEOUT`: default ms `Minimenu.wait_click` waits.
- `SUBMENU_TIMEOUT`: default ms `Minimenu.open_submenu` waits.
- `CLOSE_ATTEMPTS`: how many times `Minimenu.close` moves away, rereading the menu each time, since the way out can open another submenu under the mouse.
- `EDIT_TIMEOUT`: default ms `Minimenu.open_editor` waits for edit mode, and the edit helpers wait for a click to show.
- `SAVE_TIMEOUT`: ms the edit helpers wait for the client to save the swaps after closing the menu.
- `SHIFT_MS`: ms range the edit helpers wait between pressing Shift and right-clicking, so the client sees Shift held when the menu opens.
- `CONTROL_MS`: ms range the edit helpers rest on a button before clicking it. The client closes the menu on a click that comes before it has seen the mouse on the button.

## Minimenu.entries

Definition:
```luau
function Minimenu.entries(): { MenuEntry }?
```
All menu lines, top first. While open, exactly the rows shown, so indices match `Minimenu.row`; while closed, in the order the client will show them, with the account's entry swaps applied, so line 1 is the left click (see `Host.menu`).

Example:
```luau
for i, entry in ipairs(Minimenu.entries() or {}) do
	print(i, entry.option, entry.target)
end
```

## Minimenu.first_entry

Definition:
```luau
function Minimenu.first_entry(except: { string }): MenuEntry?
```
The topmost menu line whose option isn't in `except`, or nil when there is none.

Example:
```luau
local entry = Minimenu.first_entry({ "Cancel", "Walk here" })
print(entry and entry.option)
```

## Minimenu.wait_entry

Definition:
```luau
function Minimenu.wait_entry(except: { string }, timeout_ms: number, poll_ms: number): MenuEntry?
```
Polls `Minimenu.first_entry(except)` every `poll_ms` until it finds a line. Nil once `timeout_ms` has passed without one.

Example:
```luau
local entry = Minimenu.wait_entry({ "Cancel", "Close" }, 800, 50)
print(entry and entry.option)
```

## Minimenu.text

Definition:
```luau
function Minimenu.text(entry: MenuEntry): string
```
A line as text, like `"Talk-to Man"`.

Example:
```luau
local entries = Minimenu.entries() or {}
print(entries[1] and Minimenu.text(entries[1]))
```

## Minimenu.uptext

Definition:
```luau
function Minimenu.uptext(): string?
```
Text of what a left click does, with the account's entry swaps applied, as the game's own up-text shows it. Empty when nothing is under the mouse.

Example:
```luau
print(Minimenu.uptext())
```

## Minimenu.swaps

Definition:
```luau
function Minimenu.swaps(alt: boolean?): { Host.EntrySwap }
```
The account's entry swaps as the client holds them (`Host.entry_swaps`): the plain ones, or with `alt` the ones applied while Shift is held. An edit shows as soon as the client makes it. Empty while logged out or when the agent can't find them.

Example:
```luau
print(#Minimenu.swaps())
```

## Minimenu.swap_for

Definition:
```luau
function Minimenu.swap_for(target: string, id: number?, alt: boolean?): Host.EntrySwap?
```
The first swap from `Minimenu.swaps(alt)` for a subject, matched as the client matches it: a swap keyed by id needs a line's `id`, any other compares the name, ignoring case, colour tags and anything from `(level-` on, with `*` matching any run of characters. A swap with a `path` orders a submenu's own list, so it never matches. Nil when the subject has none.

Example:
```luau
local swap = Minimenu.swap_for("Hellhound")
print(swap and #swap.options)
```

## Minimenu.left_click

Definition:
```luau
function Minimenu.left_click(alt: boolean?): MenuEntry?
```
The line a left click runs now: the first of `Minimenu.entries`, since a closed menu is already in swapped order. With `alt`, the line a Shift-click runs, and nil when its subject has no Shift swap: Shift-click then depends on the game's shift-drop setting.

Example:
```luau
local entry = Minimenu.left_click()
print(entry and Minimenu.text(entry))
```

## Minimenu.matches

Definition:
```luau
function Minimenu.matches(entry: MenuEntry, option: string, target: Target?): boolean
```
Whether a line has `option` and matches `target`.

Example:
```luau
local entries = Minimenu.entries() or {}
print(entries[1] and Minimenu.matches(entries[1], "Walk here"))
```

## Minimenu.find

Definition:
```luau
function Minimenu.find(option: string, target: Target?): (number?, { MenuEntry }?)
```
Index of the first matching line (nil when absent) and all lines (nil only when the menu can't be read). Nil index with lines means "not there yet".

Example:
```luau
print(Minimenu.find("Walk here"))
```

## Minimenu.has

Definition:
```luau
function Minimenu.has(option: string, target: Target?): boolean
```
Whether the menu currently offers the option.

Example:
```luau
print(Minimenu.has("Walk here"))
```

## Minimenu.row

Definition:
```luau
function Minimenu.row(index: number, level: number?): Geometry.Box?
```
Click box for line `index` of the open menu or its submenu at `level`, from the client's layout (`Host.menu_layout`), kept near the mouse. Nil when the menu isn't open or the line is scrolled out of view.

Example:
```luau
local box = Minimenu.row(2)
print(box and box.x1, box and box.y1)
```

## Minimenu.select

Definition:
```luau
function Minimenu.select(option: string, target: Target?): boolean
```
Right-clicks at the mouse, waits up to 1.5 s for the menu and clicks the option. `false` without right-clicking when the option isn't offered; if it vanished after opening, clicks the last line (Cancel) and returns `false`.

Example:
```luau
local Mouse = require("@volcren/mouse")

Mouse.move({ x = 300, y = 300 })
print(Minimenu.select("Walk here"))
```

## Minimenu.clicked

Definition:
```luau
function Minimenu.clicked(): MenuClick?
```
The line the game last acted on, with the mouse position and its age. Nil when unavailable.

Example:
```luau
local click = Minimenu.clicked()
print(click and Minimenu.text(click.entry))
```

## Minimenu.wait_click

Definition:
```luau
function Minimenu.wait_click(before: MenuClick?, timeout_ms: number?): MenuClick?
```
Waits up to `timeout_ms` (default `CLICK_TIMEOUT`) for a click newer than `before` (read with `Minimenu.clicked()` just before clicking). Nil on timeout or when unavailable.

Example:
```luau
local Mouse = require("@volcren/mouse")

local before = Minimenu.clicked()
Mouse.click({ x = 300, y = 300 })
local click = Minimenu.wait_click(before)
print(click and Minimenu.text(click.entry))
```

## Minimenu.is_open

Definition:
```luau
function Minimenu.is_open(): boolean
```
Whether the right-click menu is open, read from the client's menu object. Errors when the agent lacks the offset.

Example:
```luau
print(Minimenu.is_open())
```

## Minimenu.wait_open

Definition:
```luau
function Minimenu.wait_open(timeout_ms: number?): boolean
```
Waits up to `timeout_ms` (default 600) for the menu to open, without clicking. The client shows a right-click's menu a frame or more after the press.

Example:
```luau
print(Minimenu.wait_open())
```

## Minimenu.open

Definition:
```luau
function Minimenu.open(timeout_ms: number?): boolean
```
Right-clicks at the mouse and waits up to `timeout_ms` (default 600) for the menu. Returns `true` at once when already open.

Example:
```luau
print(Minimenu.open())
```

## Minimenu.bounds

Definition:
```luau
function Minimenu.bounds(margin: number?, level: number?): (Geometry.Box?, Host.Connection?)
```
Client-pixel box of the open menu (or submenu at `level`) from the client's layout, grown by `margin` interface units (default 0), plus the connection. Fixed while open. Nil when closed.

Example:
```luau
local box = Minimenu.bounds()
print(box and box.x1, box and box.y2)
```

## Minimenu.hover_bounds

Definition:
```luau
function Minimenu.hover_bounds(level: number?): Geometry.Box?
```
Client-pixel area the mouse can stay in without the client closing the menu (or submenu at `level`): the layout grown by the client's own margin plus rounding. Nil when closed.

Example:
```luau
local area = Minimenu.hover_bounds()
print(area and area.x1, area and area.x2)
```

## Minimenu.overlaps

Definition:
```luau
function Minimenu.overlaps(area: Geometry.Box): boolean
```
True when the menu is open and the hover area of it or any open submenu touches `area`. `Clickbox.hover` uses it to close a menu covering its target.

Example:
```luau
local Geometry = require("@volcren/geometry")

print(Minimenu.overlaps(Geometry.Box.new(300, 200, 340, 240)))
```

## Minimenu.close

Definition:
```luau
function Minimenu.close(timeout_ms: number?): boolean
```
Closes the menu by moving the mouse to a random client spot outside every open level grown by `MARGIN` (Escape doesn't close it), then waits up to `timeout_ms` (default 600). `true` when closed.

Example:
```luau
print(Minimenu.close())
```

## Submenus

A line with `entry.submenu == true` opens a submenu when hovered.

## Minimenu.submenu

Definition:
```luau
function Minimenu.submenu(level: number?): Host.MenuSubmenu?
```
The open submenu at `level` (deepest by default): its `entries`, the parent `row` and its layout. Nil when none is open.

Example:
```luau
local sub = Minimenu.submenu()
print(sub and sub.row, sub and #sub.entries)
```

## Minimenu.has_submenu

Definition:
```luau
function Minimenu.has_submenu(option: string?, target: Target?): boolean
```
Whether the open menu has a line (matching `option`/`target` when given) that opens a submenu. Always `false` while closed.

Example:
```luau
print(Minimenu.has_submenu("Reminisce"))
```

## Minimenu.is_submenu_open

Definition:
```luau
function Minimenu.is_submenu_open(level: number?): boolean
```
Whether a submenu at `level` (default 1) is open.

Example:
```luau
print(Minimenu.is_submenu_open())
```

## Minimenu.open_submenu

Definition:
```luau
function Minimenu.open_submenu(option: string?, target: Target?, timeout_ms: number?): boolean
```
Opens the menu if needed, hovers the first submenu line (matching `option`/`target`) and waits up to `timeout_ms` (default `SUBMENU_TIMEOUT`). No-op when already open; `false` when no line has a submenu.

Example:
```luau
local Inventory = require("@volcren/inventory")

Inventory.hover_slot(0)
print(Minimenu.open_submenu("Reminisce"))
```

## Minimenu.submenu_entries

Definition:
```luau
function Minimenu.submenu_entries(option: string?, target: Target?): { MenuEntry }?
```
Lines of the open submenu, opening one with `open_submenu(option, target)` first when none is open.

Example:
```luau
for i, entry in ipairs(Minimenu.submenu_entries("Reminisce") or {}) do
	print(i, entry.option)
end
```

## Minimenu.find_submenu

Definition:
```luau
function Minimenu.find_submenu(option: string, target: Target?): (number?, { MenuEntry }?)
```
Like `Minimenu.find` for the deepest open submenu; lines are nil when none is open.

Example:
```luau
print(Minimenu.find_submenu("History and Hearsay"))
```

## Minimenu.hover_submenu

Definition:
```luau
function Minimenu.hover_submenu(option: string, target: Target?): boolean
```
Moves sideways from the parent line into the submenu, then onto the matching line, so no other line's submenu opens; never uses deliberate mouse misses. `false` when no submenu is open or the option is absent.

Example:
```luau
if Minimenu.open_submenu("Reminisce") then
	print(Minimenu.hover_submenu("History and Hearsay"))
end
```

## Minimenu.select_submenu

Definition:
```luau
function Minimenu.select_submenu(option: string, target: Target?, parent: string?): boolean
```
`open_submenu(parent)`, `hover_submenu(option, target)`, then a click. The click is made only with the mouse on the line's own row, so a menu that moved can't send it to the line beside it. `parent` nil means any submenu line.

Example:
```luau
local Inventory = require("@volcren/inventory")

Inventory.hover_slot(0)
print(Minimenu.select_submenu("A Dark Disposition", nil, "Reminisce"))
```

## Edit mode

The header's edit button turns the open menu into its editor, where the account's entry swaps are changed: one line per subject, whose submenu lists its options with buttons to move them first, move them down, hide them or promote them, then Reset. The client saves the swaps when the menu closes. `Host.menu_layout` describes the editor (`editing`, and `controls` on each submenu line). The helpers below right-click at the mouse, so hover the thing first; they click only inside the menu, checking it is still open right before each click, and confirm the result from the swaps the client holds (`Minimenu.swaps`). The client changes those as soon as a button is clicked and writes the files when the menu closes.

## Minimenu.is_editing

Definition:
```luau
function Minimenu.is_editing(): boolean
```
True while the open menu is in edit mode.

Example:
```luau
print(Minimenu.is_editing())
```

## Minimenu.open_editor

Definition:
```luau
function Minimenu.open_editor(timeout_ms: number?): boolean
```
Clicks the open menu's edit button and waits up to `timeout_ms` (default `EDIT_TIMEOUT`) for edit mode. `true` at once when already in it; `false` when the menu is closed.

Example:
```luau
if Minimenu.open() then
	print(Minimenu.open_editor())
end
```

## Minimenu.set_left_click

Definition:
```luau
function Minimenu.set_left_click(option: string, target: string, alt: boolean?): boolean
```
Makes `option` the left click on `target` (the subject's name, like "Hellhound"): right-clicks at the mouse (holding Shift with `alt`, for the Shift swaps), opens edit mode, opens the subject and moves `option` first, then closes the menu. `true` once the client's swaps put `option` first (or drop the line, when that order is the client's own), and at once when they already do or the client's order already has `option` first. `false` when the menu doesn't offer the subject or option, or the change doesn't show within `SAVE_TIMEOUT`.

Example:
```luau
local Host = require("@volcren/host")
local Npcs = require("@volcren/npcs")

local guard = Npcs.nearest("Sergeant Strongstack", Host.players()[1])
if guard and Npcs.hover(guard) then
	print(Minimenu.set_left_click("Walk here", "Sergeant Strongstack"))
end
```

## Minimenu.reset_swap

Definition:
```luau
function Minimenu.reset_swap(target: string, alt: boolean?): boolean
```
Resets `target`'s swaps to the client's order: right-clicks at the mouse (holding Shift with `alt`), opens edit mode and the subject, clicks Reset, waits up to `EDIT_TIMEOUT` for the client to drop the swap, and closes the menu. `true` once the client's swaps have none for `target`, or at once when they had none.

Example:
```luau
local Host = require("@volcren/host")
local Npcs = require("@volcren/npcs")

local guard = Npcs.nearest("Sergeant Strongstack", Host.players()[1])
if guard and Npcs.hover(guard) then
	print(Minimenu.reset_swap("Sergeant Strongstack"))
end
```
