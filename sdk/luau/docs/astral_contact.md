# AstralContact

The Lunar spell Astral Contact, which talks to an NPC from anywhere, and its contact list (group 75).

```luau
local AstralContact = require("@volcren/astral_contact")
```

After an NPC has been contacted, the spell's menu offers that NPC by name ("Amy", "Dark Mage") and sometimes NPC-specific options such as Amy's "Last-tier contract". Picking one skips the contact list. Otherwise the spell is cast, the list opens, and the NPC's entry is scrolled into view and picked with `Contact <name>`. The list keeps three children per NPC in group 75 child 4: the clickable box, then two more, of which the third holds the NPC's name.

None of these functions wait for the NPC to answer: what comes after the pick (a dialogue, a chat message telling you to meet them in person) differs per NPC, so the caller waits for it.

## Constants

Definition:
```luau
AstralContact.SPELL = "Astral Contact"
AstralContact.GROUP = 75
AstralContact.VIEW = 3
AstralContact.LIST = 4
AstralContact.OPEN_MS = 8000
AstralContact.MENU_MS = { 250, 500 }
AstralContact.NOTCH_PIXELS = 79
AstralContact.MAX_SCROLLS = 12
AstralContact.ENTRY_INSET = 12
```
- `VIEW`, `LIST`: the list's visible area and the child holding the entries.
- `OPEN_MS`: how long `from_list` waits for the list after the cast.
- `MENU_MS`: the pause on the hovered spell before its menu is read.
- `NOTCH_PIXELS`, `MAX_SCROLLS`: one mouse wheel notch in the list, and the most scroll bursts before giving up.
- `ENTRY_INSET`: pixels kept clear of an entry's edges when clicking it.

## AstralContact.can_cast

Definition:
```luau
function AstralContact.can_cast(): boolean
```
Whether the spell can be cast now: on the Lunar spellbook with the level and runes (`Magic.can_cast`).

Example:
```luau
print(AstralContact.can_cast())
```

## AstralContact.is_open

Definition:
```luau
function AstralContact.is_open(): boolean
```
Whether the contact list is open.

Example:
```luau
print(AstralContact.is_open())
```

## AstralContact.entry

Definition:
```luau
function AstralContact.entry(name: string): Widget?
```
The clickable box of the NPC called `name` in the open list, shown or not; nil when it isn't there.

Example:
```luau
print(AstralContact.entry("Dark Mage") ~= nil)
```

## AstralContact.scroll_to

Definition:
```luau
function AstralContact.scroll_to(name: string): Widget?
```
Scrolls the open list until the NPC's whole entry is in view, in bursts of 1 to 3 notches, and returns it. Nil when the NPC isn't listed or the list stops moving.

Example:
```luau
local entry = AstralContact.scroll_to("Dark Mage")
```

## AstralContact.shortcut

Definition:
```luau
function AstralContact.shortcut(options: { string }): string?
```
Hovers the spell and returns the first of `options` its menu offers, in the order given; nil when none is there or the spell can't be hovered. The spellbook must be open.

Example:
```luau
print(AstralContact.shortcut({ "Last-tier contract", "Amy" }))
```

## AstralContact.from_list

Definition:
```luau
function AstralContact.from_list(names: string | { string }): (boolean, string?, string?)
```
Casts the spell, waits for the list, scrolls to the first of `names` it holds and picks `Contact <name>`. Several names are for an NPC that a quest replaces with another. Returns whether the pick was made, the reason when it wasn't, and the name picked.

Example:
```luau
local ok, why = AstralContact.from_list("Dark Mage")
```

## AstralContact.contact

Definition:
```luau
function AstralContact.contact(names: string | { string }, shortcuts: { string }?): (boolean, string?, string?)
```
Contacts the NPC: closes what is in the way, opens the spellbook, then picks the first of `shortcuts` (by default `names`) the spell's menu offers, or goes through the list. Returns whether the pick was made, the reason when it wasn't, and the option picked. The reason starts with `Astral Contact can't be cast` when the account can't cast it.

Example:
```luau
local ok, why = AstralContact.contact("Dark Mage")
if ok then
	print("waiting for the Dark Mage to answer")
else
	print(why)
end
```
