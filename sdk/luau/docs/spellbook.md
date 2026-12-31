# Spellbook

Swaps the spellbook from anywhere, at the house's altar or one of the real ones, whichever is quickest to reach and use.

```luau
local Spellbook = require("@volcren/spellbook")
```

- **The house.** `House.seen` says which altar is built: the House tab of the game's Account Settings panel until a survey sees the inside. The Altar of the Occult ([OccultAltar](occult_altar.md)) gives every book. The Ancient, Lunar and Dark altars swap at once on "Venerate", without a dialogue.
- **The real altars** (`PLACES`). The Ancient Pyramid's altar takes all prayer points with it. The Dark Altar in Arceuus only looks like one: its "Venerate" doesn't swap, so Tyss, who stands beside it, is asked instead.
- **Back to standard.** An altar for one book gives that book, or the standard one when its book is already in use. So the way back to standard is one use of the current book's altar, or two of any other.

An altar that can't be reached or used is left out and the next best is tried. The player stays where the swap was made; what the new book can teleport to counts for the way on.

## Constants

Definition:
```luau
Spellbook.QUESTS = { ancient = "Desert Treasure I", lunar = "Lunar Diplomacy" }
Spellbook.PLACES = { { name = "the Ancient Pyramid's altar", ... }, { name = "the Astral Altar", ... }, { name = "Tyss", ... } }
Spellbook.HOUSE_ALTARS = { ancient_altar = "ancient", lunar_altar = "lunar", dark_altar = "arceuus" }
Spellbook.OCCULT = "occult_altar"
Spellbook.VENERATE = "Venerate"
Spellbook.USE_TICKS = 5
Spellbook.NEAR = 5
Spellbook.LOAD_TIMEOUT_MS = 5000
Spellbook.STILL_MS = 1200
Spellbook.SWAP_TIMEOUT_MS = 8000
Spellbook.POLL_MS = 100
```
- `HOUSE_ALTARS`, `OCCULT`: `House.FURNITURE` kinds.
- `USE_TICKS`: what one use of an altar counts for against the trip.
- `LOAD_TIMEOUT_MS`: how long a real altar may take to show up on arrival.
- `STILL_MS`: how long the player stands still at a real altar before it is clicked. The pyramid's tunnel ends beside the altar while its room still loads, and a moment later the game steps the player a tile away, which cancels a click made before that.

## Spellbook.Book

Definition:
```luau
export type Book = "standard" | "ancient" | "lunar" | "arceuus"
```
`Spellbook.Book` is a frozen table of them (`Standard`, `Ancient`, `Lunar`, `Arceuus`).

## Spellbook.Place

Definition:
```luau
export type Place = { name: string, book: Book, option: string, object: number?, tile: Host.NavTile }
```
A real altar by its object id, or without one an NPC by `name`.

## Spellbook.unlocked

Definition:
```luau
function Spellbook.unlocked(book: Book): boolean
```
Whether the account has done the quest the book needs.

Example:
```luau
local Spellbook = require("@volcren/spellbook")

print(Spellbook.unlocked("lunar"))
```

## Spellbook.swap

Definition:
```luau
function Spellbook.swap(book: Book): (boolean, string?)
```
Swaps to `book`, as described above; true at once when it is already in use. Starts from any state `Handoff.settle` can settle. False and why when the book isn't unlocked or no altar worked.

Example:
```luau
local Spellbook = require("@volcren/spellbook")

local swapped, why = Spellbook.swap(Spellbook.Book.Lunar)
assert(swapped, why)
```
