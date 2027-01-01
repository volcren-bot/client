# Transports

## Transports.split

Definition:
```luau
function Transports.split(name: string): (string, string?)
```
Splits a spell row's name into the game's spell and the menu option: `Varrock Teleport: Grand Exchange` is the spell `Varrock Teleport` with option `Grand Exchange`, `Teleport to House (Inside)` the option `Inside`. The house teleport's rows are the exception when cast, see `Transports.cast`.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.split("Camelot Teleport: Seers'"))
```

## Transports.wilderness_level

Definition:
```luau
function Transports.wilderness_level(x: number, y: number): number
```
The wilderness level of a tile, 0 outside it.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.wilderness_level(3100, 3600))
```

## Transports.quests_done

Definition:
```luau
function Transports.quests_done(t: Transport, known: { [string]: boolean }?): boolean
```
Whether every quest a transport needs is complete, read through `Journal`. `known` remembers the answers, so one plan asks about each quest once.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.quests_done(transport)
```

## Transports.walk_ticks

Definition:
```luau
function Transports.walk_ticks(a: Tile, b: Tile): number
```
An estimate of the game ticks to walk between two tiles.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.walk_ticks({ x = 0, y = 0 }, { x = 100, y = 40 }))
```

## Transports.choose

Definition:
```luau
function Transports.choose(from: Tile, goal: Tile, options: Options?): Choice?
```
The first transport to use on the best way from `from` to `goal`, or nil to walk. The way is a shortest path over the start, the goal and the ends of every usable transport: walking joins two points only when `Host.world_reach` says the first can walk to the second, by the climbs, links and shortcuts the player can use, each in its own direction, so a goal across the water is reached through a ship; a spell or item leaves from anywhere; the rest leave from their tile.

Walks are costed by straight-line distance, except the walk straight from `from` to `goal` when it can be walked and is `PLANNED_WALK_TILES` (`min` to `max`) tiles apart: that one is costed along the route `Host.nav_plan` finds with the usable shortcuts, so a winding walk (round a mountain, say) counts its real length when weighed against a transport. A straight line is never longer than the real walk, so the best way found can still lean on a walk through a wall, to a transport's start or from where it lands. Tiles apart is counted with the underground folded onto the surface above it, so a walk into a cave is costed along its route too; counted raw, an underground end looked 6400 tiles away, and the walk from Darkmeyer to the caves under Mort Myre was costed as straight lines between its climbs, 125 ticks for 560 tiles, which beat the teleport to Ver Sinhaza. Each walk on it that far apart is then costed along the planner's route and the way is searched again, up to `PLANNED_WALK_SEARCHES` times, until the best way has no walk left to cost. Every way found is costed in full, and the cheapest is kept, so when the searches run out first a way whose walks came out long can't win on its estimates; it must still save enough over walking. A trip that ends on `from` ends at the start itself, so its walks on are the start's own, and a trip from anywhere that lands within `LAND_DISTANCE` of `from` on its plane is left out, because using it can't be told from not landing. Otherwise a teleport to where you stand looked like a way out once the searches ran out before the same walk from the start was costed, and was cast again and again. A way never has two walks in a row: the search keeps, for every place, whether it was reached on foot or by a transport, and walks on only from a transport or the start. Without that, a planned walk that came out long was split at whichever transport's end lay beside it into two new straight lines, and every split took a search of its own. A walk the planner can't cost is followed climb by climb with `Host.world_route` (up to `WALK_CLIMBS` climbs) and costed as straight lines from each climb to the next, and left out when that finds no way. The straight line alone puts an underground place on top of the surface above it, so on its own it makes the Games necklace to Tears of Guthix a few tiles from the fairy ring near the Kalphite Lair, when the way out runs through the swamp caves. Reach follows each climb in its own direction, the rule the walker checks with before it walks (`Transports.walkable`), so a place you can only drop into (Tears of Guthix, from the swamp caves) isn't walked out of. When the planner joined landmasses through climbs either way round, a walk out of Darkmeyer looked possible to it and not to the walker, and a script that teleported there stopped with no way on.

Nil when walking is possible and no transport saves `MIN_SAVING_TICKS`, when none is usable, or when the goal can't be reached at all. A goal that looks cut off but is within `CONFIRM_WALK_TILES` is asked of the planner first (`Host.nav_plan`): landmasses don't see every way through, and a goal the planner reaches is walked.

Usable means the row's varbit tests hold and its skills, quests and items are met (items count in the inventory, worn or, for runes, in the rune pouch), and a spell is on the current spellbook. Spells are judged by that row rather than by the spellbook's icon (`Magic.can_cast`), which the game only redraws while the tab is shown, so runes just taken from the bank count at once. A transport that failed in the last `RETRY_AFTER_MS` is out.

**Preferring the house.** With `options.prefer_house`, once the house can be reached (a usable way in, or already inside), any trip that lands within `PREFER_HOUSE_NEAR` (20) tiles, same plane, of where a usable house teleport (Nexus, box, mounted piece, house fairy ring or spirit tree) lands is left out, so the way goes through the house even when it is slower. Walking links and the groups in `NOT_REPLACED_BY_HOUSE` (passages, gates, levers, the house itself) are never left out, nor is anything when there is no way in.

**The Wilderness.** A trip never goes from safety into the Wilderness unless a script asks, with `options.wilderness = true` for one plan or `Transports.WILDERNESS = true` for all of them. From outside, nothing that starts or ends in it is chosen, except a trip that lands in the Ferox Enclave when the goal is inside it too (`Ferox.contains`): that's how Clan Wars and Last Man Standing are reached. The Enclave is safe, and with the goal inside, no walk through the Wilderness follows. Its bounds are approximate. Once you are in it, a trip that leaves it or stays inside it is fine, but walking out to a start in safety that leads back in isn't. A goal in the Wilderness doesn't count as asking, and `Walker.walk` refuses to walk there from safety unless the same setting is on. The player's own house is left out: the data puts it where "Teleport to House" lands, a stand-in for an instance somewhere else. Fares are not weighed against time.

`options.exclude` names what never to use: a spell's or item's name, a charter's or ride's label, a minigame's activity (`Castle Wars`), or a group: `spells`, `minigames`, `items`, `charter`, `ride`, `canoes`, `portals`, `house`, `gates`, `levers`, `passages`, or a network's kind (`fairy_rings`).

**Passages.** `transports.tsv` has about 600 rows too far for the planner: a tunnel, a cart, or a ladder to another part of the map. That means more than 15 tiles on one plane, or more than 350 when the plane changes. The chooser takes them as whole trips through `Transports.ride`, under the group `passages`, with their requirements and the Wilderness rule like any row. They aren't among the toggles on the Transport tab of the Account Settings panel, because turning them off would cut places off. `Join Castle Wars` is left out, along with these entrances: Wintertodt's Door of Dinh, Zalcano's platform, the Giant Mole's mole hills, the Corporeal Beast's cave, Puro-Puro's crop circle, the Mage of Zamorak, the Ancient Cavern's whirlpool, the Trollweiss sled and the statues that start the Moons of Peril. Their ways back out stay in. This only covers rows too far for the planner, so a boss entrance among the nearer climbs is still usable.

**Doors that ask for something.** A row of one tile with "Open" and a requirement (a guild's door, a locked gate) goes one way, and a guild's often only asks on the way in. When the player doesn't meet it, the planner won't step through that way, though it can still walk out the other way. On the world map these doors split the landmasses, so a goal behind one has no way on foot until the row is allowed. The other one-tile rows (`Pick-lock`, `Slash Web`, `Jump-over`) are links, as stiles are.

**Guards.** Some NPCs push the player back out of an area that has no wall until they have been talked to once. The injector adds a one-tile `Talk-to` row for each step in past one (`GUARDS` in its `travel.rs`), asking for what the guard asks for before he lets anyone in, so the planner treats it like a door that asks for something. `Transports.GUARDS` names, by the row's menu, the varbit that reads `open` once the guard has let the account in and the dialogue option that asks. While the account meets the row, planning takes that varbit as already open, so rows that need it (the cave behind Haris needs 6076=1) are usable, and `Walker.walk` talks to the guard (`Transports.talk_to_guard`) before the first step past him, or at once when it stands behind him. Five failed talks shut him off for the run. Haris guards the Corsair Cove resource area and asks for Dragon Slayer I; the rocks shortcut into it asks for the same quest and isn't guarded.

**Dark areas.** The injector makes the ways into the dark areas it knows ask for `LIGHT_SOURCE=1`, and the ways into the Lumbridge Swamp Caves (the dark hole and the tunnel from Tears of Guthix) for `SAFE_LIGHT=1`: a lit light source that doesn't set off the caves' swamp gas, so not a candle, torch or oil lamp. Without one held, a dark area is cut off like any place behind a gated climb, and a teleport whose only way on is through one (the Games necklace to Tears of Guthix) isn't chosen. Lit candles, torches, the oil lamp and the lanterns count from the inventory; the mining helmet, Kandarin headgear, Firemaking and Max capes, bruma torch and lit abyssal lantern only when worn.

**The way to a fairy ring.** The user picks a preferred one per account in the game's Account Settings panel (`Host.account_settings().fairy_ring`; an account that isn't saved gets `Transports.FAIRY_RING_WAY`, the Ardougne cloak). While that teleport can be used, a way that starts with any other teleport can't go on through a fairy ring: that spends charges on something the preferred one does for free. Ways without a ring, and walking to a ring, still compete on time. When it can't be used (not held, not unlocked, failed lately, too deep in the Wilderness), the quickest way is taken as if nothing were chosen; `quickest` always does that. `Transports.withdrawals` counts the bank, so it takes the preferred item out. The ids are the keys of `Transports.FAIRY_RING_WAYS` plus `house` (any teleport into the player's house, once its ring is known) and `quickest`, and must match `injector::transports::FAIRY_RING_WAYS`.

**Planning with other items.** `options.held` replaces what is held, by item id, for the plan, gated climbs included: see `Transports.withdrawals`.

**Types the user turned off.** Anything of a type turned off for the logged-in account (the Transport tab of the game's Account Settings panel) is never chosen, whatever the script asks. See `Transports.is_enabled`.

**Requirements in a comment.** A comment above a block of rows can state a requirement, like `varbit:4566=0?COINS=200`: the items are owed while the variable is at most the value, and free once it's past it. Varbit 4566 is the Karamja elite diary, so its carts stop charging when that's done, even with no coins held. Rows that name the items themselves are the ones it applies to, and the free rows beside them (Karamja's log crossing) aren't bound. When no row in the block names them (Port Phasmatys's barriers, the Waterfall rows), the comment binds every row. A form that can't be read leaves its rows out, logged once.

**Unlocks.** `Transports.UNLOCKS` says how each `UNLOCK_*` item is met:

| Item | How |
| --- | --- |
| `UNLOCK_KARAMJA_ELITE` | Varbit 4566 is at least 1: the elite diary. |
| `UNLOCK_MOR_UL_REK` | Varbit 5646 is at least 1: a guard was shown a fire cape (1), or one was sacrificed (2). Its cache name is `inferno_sacrificed_firecape`. |
| `UNLOCK_DRAGONTOOTH` | Taken as met until refused: paying the ghost captain 500 tokens sets nothing visible under any variable name found. |
| `UNLOCK_XERICS_HONOUR` | The same, for an ancient tablet used on a talisman. The talisman itself is still needed. |

A trip taken on that assumption and refused is left out for `RETRY_AFTER_MS`, and a walk with no other way then raises its error. An unlock in `Transports.UNLOCK_REFUSALS` is refused by its own text: when a teleport item's row needs it and a dialogue shows that text, `Transports.use_item` closes the dialogue and every row needing the unlock is left out for the rest of the run. Xeric's talisman lists Xeric's Honour whether it is unlocked or not (the "Rub" submenu, and the list "Rub" opens); picking it without the unlock does nothing but open the message box (`Chatbox.MESSAGEBOX`) "The talisman does not have the power to take you there." a tick later, and the box stays until dismissed. `UNLOCK_CANOE_AXE` has its own rule (`Transports.canoe`), and `UNLOCK_BALLOON_LOG_BASKET` stays unmet: balloons use logs held, or `BALLOON_STORAGE`.

Example:
```luau
local Transports = require("@volcren/transports")

local choice = Transports.choose({ x = 3162, y = 3488, plane = 0 }, { x = 3213, y = 3424, plane = 0 })
print(choice and choice.transport.name)
```

## Transports.settle

Definition:
```luau
function Transports.settle()
```
Waits for the new scene to load after a trip: the client is back in its logged-in state, for at most `SETTLE_TIMEOUT_MS`.

Example:
```luau
local Transports = require("@volcren/transports")

Transports.settle()
```

## Transports.cast

Definition:
```luau
function Transports.cast(choice: Choice): (boolean, boolean?)
```
Casts the chosen teleport and waits to land. A trip has landed on a jump between two looks that walking can't make (`LAND_DISTANCE`), a change of plane, or standing at the destination, so a player still running when the spell is cast isn't taken for one that landed. False when it didn't work; `Transports.use` then decides what to do.

**The house teleport.** Its menu always has `Cast`, which goes inside, and `Outside`; the Teleport Inside house option (varbit 4744) only changes which is the left click. The data's names say the opposite of the menu (`Teleport to House (Inside)` while the default is outside), so a house row is cast with `Cast` when it lands in the house and `Outside` otherwise, whatever its name says. With the house's default building mode on, the game opens the PIN keypad ("Housing Security System") instead of letting the player in. Every way into the house enters the saved PIN through `BankpinKeypad.enter` and the teleport then goes on by itself. When there is no PIN to enter, the keypad is closed and the second result is true, so the row is left out for a while.

A spell usually gets `LAND_TIMEOUT_MS` to land. One the data says takes longer, like the home teleports at 19 to 25 ticks, gets its duration plus `SLOW_CAST_SLACK_MS`, and must start animating within `SLOW_CAST_START_MS`; if it doesn't, the game refused it (in combat, say), and the second result is true because trying again is pointless.

The home teleports come from the data's `teleportation_spells_home`, one per spellbook: Lumbridge, Edgeville, Lunar and Arceuus. A row's `892@30` is the 30 minute cooldown: varp 892 keeps the minute since the Unix epoch of the last cast that finished, and `Host.unix_time` tells how long ago that was. A cast that is interrupted doesn't start the cooldown. Its `Duration` depends on the animation chosen for the spell (varp 4560), and the rows carry each one.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.cast(choice)
```

## Transports.travel

Definition:
```luau
function Transports.travel(from: Tile, goal: Tile, options: Options?): (boolean, boolean, boolean)
```
Takes the best transport toward `goal` if one is worth it. Returns whether one was used, whether one failed all its attempts, and whether its landing was random, so the caller has to plan again from wherever that was. `options.on_step` is passed to the walks to the transport's start, as `Walker.walk`'s `on_step`. After a failure the caller plans again from where it is: the failed one is out of the new plan, so another way is chosen. `Walker.walk` does this.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.travel({ x = 3162, y = 3488, plane = 0 }, { x = 2757, y = 3478, plane = 0 }))
```

## Transports.levels

Definition:
```luau
function Transports.levels(real_only: boolean?): { [string]: number }?
```
The player's levels by lowercase skill name (`magic`, `agility`, ...), plus `total` (the total level) and `combat` (the combat level), as the data's `Skills` column names them. Skill levels are the current ones, boosts included, the way the game checks them, or the real ones with `real_only`; total and combat always use the real levels. Nil when the skills can't be read.

Example:
```luau
local Transports = require("@volcren/transports")

local levels = Transports.levels()
print(levels and levels.combat)
```

## Transports.skills_met

Definition:
```luau
function Transports.skills_met(t: Transport, levels: { [string]: number }?): boolean
```
Whether the skill levels a transport needs are met, against `Transports.levels()` unless `levels` is given. A skill the data names that isn't known counts as not met, and is logged once. `choose` checks this before it asks the game whether a spell can be cast.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.skills_met({ skills = { { name = "Magic", level = 25 } } } :: any, { magic = 60 }))
```

## Transports.items_met

Definition:
```luau
function Transports.items_met(t: Transport, counts: { [number]: number }?, worn: { [number]: boolean }?): boolean
```
Whether the items a transport needs are held, in the inventory or worn. The `items` column is any-of groups (`|`) of all-of items (`&`), `&` binding tighter; each item is `NAME=amount` or `id=amount`, a name being a group from the data's item-variations (`COINS`, `AXE`, ...) of which any id counts. A rune group's ids include the combination runes that count as it, and its staves and offhands (an air staff, a tome of fire) meet it in any amount when worn. `counts` is the amounts by item id (read now: the inventory, worn and the rune pouch's runes) and `worn` the ids worn (read now), unless given. A token that can't be counted (an unlock such as `UNLOCK_XERICS_HONOUR`, an equipment slot such as `HEADSLOT`) makes its group not met, and is logged once.

Example:
```luau
local Transports = require("@volcren/transports")

local coins = { items = "COINS=2500" }
print(Transports.items_met(coins, { [995] = 3000 }))
```

## Transports.sail

Definition:
```luau
function Transports.sail(choice: Choice): boolean
```
Takes the chosen charter ship: walks to its dock, talks to the trader (found from the id the data names, by the client's name for it), picks the destination in the list, waits for the boat and crosses the gangplank onto the dock the data names. The fare is taken when the destination is chosen. False when it didn't work; `Transports.use` then decides what to do.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.sail(choice)
```

## Transports.allowed_climbs

Definition:
```luau
function Transports.allowed_climbs(options: { shortcuts: boolean? }?): { string }
```
The stairs, ladders, ropes and cave mouths (`climb_gated`), the links across obstacles such as stiles, logs and objects that are doors (`link_gated`) and the agility shortcuts (`shortcut_gated`) that ask for something and that the player has what they ask for, as `"x,y,plane>x,y,plane"`. The planner has every row that asks for nothing already; `Walker.walk` passes these as `allow_climbs` to `Host.nav_plan`. Kept for `VALID_FOR_MS`.

A shortcut is judged on the real (unboosted) levels, because a boost can run out on the way, and is left out when it starts or ends in the Wilderness. `shortcuts = false` (default `Transports.SHORTCUTS`) leaves all of them out. The shortcuts are the data's `agility_shortcuts`, the hops of at most 70 tiles, with the underground laid over the surface.

A Shantay pass gate into the desert (`Transports.PASS_GATES`) is kept when the elite Desert Diary is done, a pass is held, or one can be bought there: at least `PASS_COINS` coins and `PASS_FREE_SLOTS` free inventory slots, or exactly `PASS_COINS` coins, whose slot the pass takes. Holding the coins alone isn't enough without a slot.

Example:
```luau
local Transports = require("@volcren/transports")

print(#Transports.allowed_climbs({ shortcuts = false }))
```

## Transports.costs

Definition:
```luau
function Transports.costs(from: Tile, goals: { Tile }, options: Options?): { number }
```
The ticks to reach each of `goals` from `from` (in order) on the same way `choose` weighs: one shortest path over every usable transport, with walks costed by straight-line distance where `Host.world_reach` allows them. The walks on the way to the cheapest goal are then costed along their real route, as `choose` does, and the goals are searched again, up to `PLANNED_WALK_SEARCHES` times, until the cheapest goal has no walk left to cost. Only that goal's cost is checked; the others can still be too low, but not so low that they beat it. Without this an underground bank counted as lying right under the surface above it, and the chest in the Woodcutting Guild's dungeon beat the guild's own bank. A goal on no known landmass, or one nothing reaches, costs `math.huge`. Used to pick the nearest of many places, such as banks (`Bankmain.travel`).

Example:
```luau
local Transports = require("@volcren/transports")

local costs = Transports.costs({ x = 3213, y = 3424, plane = 0 }, { { x = 2725, y = 3492, plane = 0 }, { x = 3092, y = 3243, plane = 0 } })
print(costs[1], costs[2])
```

## Transports.walkable

Definition:
```luau
function Transports.walkable(from: Tile, goal: Tile, options: Options?): boolean
```
Whether `goal` can be walked to from `from` with no transport: across planes and the underground, using the map's climbs and links plus the gated ones this account can use (`Host.world_route`). A goal within `CONFIRM_WALK_TILES` that the map says no to is also asked of the planner, which sees every way through the collision. This is what `Walker.walk` asks before raising its error.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.walkable({ x = 3222, y = 3218, plane = 0 }, { x = 2965, y = 3380, plane = 0 }))
```

## Transports.house

Definition:
```luau
function Transports.house(choice: Choice): (boolean, boolean?)
```
Takes a trip from inside the player's house, by its Portal Nexus, its jewellery box or something mounted on its walls (`Mounted`; the data's `teleportation_portals_poh` and `teleportation_boxes`). A house's layout can change, so the data's single tile stands for the whole house (`House.TILE`): a tablet, a spell or the home portal arrives there, and the furniture is found by name in that visit's scene, on any floor.

A trip out of the house has landed once the player is outside it (`Transports.hub` does the same from the house). The usual sign, a jump from one tile to another, is missed when the teleport is over before the interface has closed.

**What is built.** A trip counts when `House.offers` names its furniture for its place. The variables say what the Nexus holds by name, from anywhere; the box's tier comes from the House tab and its left-click (`House.box_tier`). The rest can only be seen from inside. Until a visit, the account's House tab in the loader says what is built (`House.seen`); without it the mounted pieces, the fairy ring and the spirit tree count as not met, and no teleport is spent to find out. `choose` looks around whenever the player is in a house (`House.survey`), and from then on in that run what it saw decides, even from outside. The trip runs by `House.start_teleport`. A teleport that turns out not to be there is left out for the rest of the run, and the walk plans again from inside the house. The way out is `Transports.house_exit`, so a walk never gets stuck in there. Every way out, whether furniture or the exit portal, first drinks from the pool when it would restore something (`House.refresh`). The second result is true when trying again is pointless.

**The fairy rings and spirit trees** take the house as one more stop, once a visit has shown one (`furniture` on the network, run by `Transports.hub`): out of it, and in by code DIQ or "Your house". A Spiritual Fairy Tree counts as both.

**Not used yet:** a portal chamber's portals, its respawn portal and its obelisk. The box's Corporeal Beast is left out, like other boss rooms.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.house(choice)
```

## Transports.house_exit

Definition:
```luau
function Transports.house_exit(choice: Choice): boolean
```
Leaves the house by its portal, wherever that is.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.house_exit(choice)
```

## Transports.use_on

Definition:
```luau
function Transports.use_on(choice: Choice): boolean
```
Takes a row that uses an item on an object, like `Use Rope -> Boulder 5842`: walks there, selects the item, clicks the object and waits to stand where the row lands. These are trips for the chooser, because the planner can only click an object's own options. They need the item named in the menu, held in the inventory. A menu's item with no group in the data (a plank) leaves the row out.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.use_on(choice)
```

## Transports.wear_for_climb

Definition:
```luau
function Transports.wear_for_climb(from: Host.NavTile, to: Host.NavTile, option: string): boolean
```
Puts on what the climb between two tiles by this menu option has to be used with, from the inventory: a crossbow and mithril grapple, or climbing boots (`Transports.WORN_GROUPS`). `Walker.walk` calls it just before clicking a climb, and what it puts on stays on. True when nothing more has to go on.

Each grapple has a row with no item on the same tiles and a higher Agility level, like a wall's `Climb` at 52. When both can be used the planner only gets that one, so a high level never swaps gear for nothing. A grapple has a 1 in 25 chance of breaking when used, so the walk may lose one.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.wear_for_climb({ x = 2866, y = 3428, plane = 0 }, { x = 2869, y = 3428, plane = 0 }, "Grapple"))
```

## Transports.is_enabled

Definition:
```luau
function Transports.is_enabled(name: string): boolean
```
Whether the user has this type of transport on for the logged-in account, on the Transport tab of the Account Settings panel (`Host.account_settings`). All are on until turned off, and for an account that isn't saved. The names are `spells`, `home_teleports`, `minigames`, `items`, `quetzal_whistle`, `scroll_book`, `quetzals`, `spirit_trees`, `gnome_gliders`, `hot_air_balloons`, `fairy_rings`, `magic_mushtrees`, `magic_carpets`, `canoes`, `portals`, `wilderness_obelisks`, `house`, `charter`, `ride`, `minecarts`, `gates`, `levers` and `shortcuts`.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.is_enabled("fairy_rings"))
```

## Transports.require_enabled

Definition:
```luau
function Transports.require_enabled(name: string)
```
Raises an error that stops the script when the user has this type of transport off, with a message naming it and the setting. For a script that can't work without one; call it when the script starts. A setting can change while a script runs, and only the chooser notices that.

Example:
```luau
local Transports = require("@volcren/transports")

Transports.require_enabled("fairy_rings")
```

## Transports.canoe

Definition:
```luau
function Transports.canoe(choice: Choice): (boolean, boolean?)
```
Takes a canoe trip (the data's `canoes`): walks to the station, then `Canoe.travel` with the smallest canoe that reaches the row's end. The data's Woodcutting level for a row says how many stops it is.

**The axe.** A trip needs an axe, held or kept by a station's NPC. The game doesn't show whether one is kept: no varp changes, and the NPC's options stay the same. So with no axe held the chooser assumes one is kept, until a station says "You need an axe": then every canoe is left out and the walk plans again without them. A change in the axes held brings them back; the same axe doesn't, because the game also says this of an axe too high a level to use. The second result is true when trying again is pointless.

A canoe already floating at the station is used as it is, and if it's too small for the trip, that row is left out for `RETRY_AFTER_MS`.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.canoe(choice)
```

## Transports.hub

Definition:
```luau
function Transports.hub(choice: Choice): boolean
```
Takes a trip of one of the networks whose data lists the starts and the ends apart: the quetzals (`quetzals`), spirit trees (`spirit_trees`), the Lovakengj minecarts (`minecarts`), magic mushtrees (`magic_mushtrees`), gnome gliders (`gnome_gliders`), hot air balloons (`hot_air_balloons`) and fairy rings (`fairy_rings`). It walks to the start tile beside the tree, ring or pilot, has the interface module choose the destination by its name, and waits to land. A quetzal trip to the game's last site mostly uses "Last-destination" on Renu instead of the map (see `Transports.whistle` for how often). A quetzal site whose landing site isn't built (`Quetzal.is_built`) is left out. A spirit tree place that is drawn grey (not unlocked), or a mushtree that isn't in the list (not grown), fails the trip. False when it didn't work; `Transports.use` then decides what to do.

The chooser pairs the starts and the ends as it plans, at the end row's duration plus the interface's slack (none for the spirit trees: the trip takes about a tick, so the rows' 3 ticks already cover the list): every start goes to every end not within the network's radius of it (5 tiles; 6 for the gliders and rings, 7 for the balloons). The rows around one tree (within 4 tiles with the same click) are one start. A start or end the player can't use is left out, and the Wilderness follows the rule under `Transports.choose`. A balloon is only used with its log in the inventory (`Balloon.holds_log`), because logs in storage can't be read before a flight; `Transports.BALLOON_STORAGE = true` counts on those too (`Balloon.has_log`). A network can also have a gate of its own: `Fairyring.can_use` for the rings, and Bone Voyage for the mushtrees, whose rows name no quest; the answer is kept for `VALID_FOR_MS`.

**Random landings.** Without the Wilderness hard diary, the Wilderness obelisks (`wilderness_obelisks`) land at any of the six with equal odds. A trip to one of them then costs as many activations as there are obelisks, the average until it comes up, so it is only taken when that beats walking. Landing at another obelisk counts as a trip: the walk plans again from there, and activates again only if that is still the best way.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.hub(choice)
```

## Transports.ride

Definition:
```luau
function Transports.ride(choice: Choice): (boolean, boolean?)
```
Takes a boat, ferry, train cart or magic carpet (the data's `boats`, `ships`, the Keldagrim part of `minecarts`, and `magic_carpets`): whole trips from one tile to another, made by clicking an NPC or an object. It walks to the tile the trip is boarded from, finds the NPC with the id the data's menu column ends with (else the object, which it reaches with `Objects.approach`, so a trapdoor behind a counter or a closed door is walked round to; with neither, the object within `RIDE_NPC_RANGE` named by the rest of the menu, since game updates change ids the data still has), clicks it with the option the menu starts with (the data doesn't mark where the option ends and the name begins, so every beginning is tried, longest first), then follows the dialogue until it lands: the option that names the destination, else a yes, and "continue". When a game message says the trip needs a ticket, it buys one from the nearest conductor, answering where to with the destination's name in `TICKET_STOPS` (the data doesn't name the Keldagrim stops), and clicks again. When no option can be picked it gives up and logs the options it saw. False when it didn't work; the second result is true when the conversation ended with no trip (a captain who refuses the account), so trying again is pointless.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.ride(choice)
```

A portal (`teleportation_portals`) is the same trip: clicking it, and for one that asks where to go, like Soul Wars's, the data's label picks the answer. The Clan Wars free-for-all portal is left out, as a PvP arena. The Castle Wars team portals need an empty head and cape slot, which the data's `HEADSLOT` and `CAPESLOT` say and can't be checked, so they are left out too.

A magic carpet is the same trip with a slower end. The rug merchants all answer "Travel" with a list of places, some have an empty name in the NPC list, and the number in the data's label ("3: Nardah") is ignored because it moves. The ride glides the whole way, then hovers, then walks the player off the carpet, and the game ignores clicks until that is over, so the trip isn't done until the player has left the pose `CARPET_POSE` and the server has stopped moving it. A merchant that says nothing after the click is given up on after `CARPET_SILENT_MS`. A way with a carpet doesn't need `MIN_SAVING_TICKS`, only to be no slower than walking (unless a plan sets `min_saving_ticks`), and each ride's cost has `CARPET_BONUS_TICKS` taken off, so a ride beats a walk of about the same length. The fare in the data need not be held once the Desert hard diary is done, which makes the rides free (`Diaries.tier`).

## Transports.dialogue_pick

Definition:
```luau
function Transports.dialogue_pick(options: { { text: string } }, hints: { string }): string?
```
The text of the dialogue option to pick for a ride: the first that contains one of `hints` (pieces of the destination's name, lowercase, four letters or more), else the first that starts with a yes (`yes`, `ok`, `sure`, `pay`, `go`, `travel`, `take`, `accept`, `board`); nil when there is none.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.dialogue_pick({ { text = "Brimhaven" }, { text = "No thanks" } }, { "brimhaven" }))
```

## Transports.use_item

Definition:
```luau
function Transports.use_item(choice: Choice): (boolean, boolean?)
```
Uses a teleport item (`kind = "item"`: jewellery, capes, crystals, tablets; the data's `teleportation_items`) held in the inventory or worn; of several pieces the row allows, the one with the fewest charges is used (by the `(n)` in its name; none comes last, then the inventory before the worn one). `choice.spell` is the item's name and `choice.option` the destination ("Burthorpe"; a destination behind several menus is written "Fishing Teleports: Fishing Guild"; nil for an item with one). How the destination is picked, in order:

1. The row's item is written with an option in brackets (`Teleport to House tablet (Outside): Outside the house`): the data adds these rows only when that option isn't the item's left-click default (varbit 4744 for the house tablet), so the option of that name is clicked when the menu has one. An item whose own name ends in brackets (`Enchanted lyre (i)`) has no such option and goes on to 2.
2. The item's own menu names it (a crystal's "Lletya"): that option is clicked. Some items name a place one way when worn and another in the inventory: a worn Ardougne cloak offers "Ardougne Farm", a carried one "Farm Teleport"; a carried Max cape offers "Feldip Hills", a worn one "Carnivorous chinchompas". The data has one name, and `Transports.OTHER_OPTIONS` maps it to the other, here and in submenus.
3. A submenu of the item's right-click menu lists it (the minimenu's "Rub" > "Burthorpe"): picked there. The menu is opened to look whenever 2 finds nothing, since the client builds submenus only when the menu opens: hovering never shows whether an entry has one. This is the quicker way, so it is taken with probability `ITEM_SUBMENU_BASE` (0.7) plus the rest weighted by the account's `Biometrics.CHOOSEOPTION`.
4. Otherwise, or when the biometrics say so, the submenu's option is clicked and the dialogue it opens is answered (by key, else by click if the key doesn't take), or the place is clicked in the list or map it opens (the generic `menu_new` list read by `Mounted`: Xeric's talisman's, the Construction cape's; the Pendant of Ates map read by `Ates`). If the option opens neither within `ITEM_DIALOGUE_MS` (the max cape's list), the submenu is used after all.
5. An item with no destination to name ("Teleport", "Break", "Weiss") has its option clicked.

Waits `ITEM_TIMEOUT_MS` to land. The second result is true when trying again is pointless (item not held, destination not offered, or an unlock in `UNLOCK_REFUSALS` was refused, see **Unlocks** under `Transports.choose`). A destination that is offered but whose line neither key nor click picks is a miss to retry, not a refusal: a missed click on "Ferox Enclave." once left the ring out and sent a walk through the Wilderness. The planner (`choose`) prices an item by the data's `Duration`, `ITEM_SLACK_TICKS`, and for a consumable one `ITEM_CHARGE_TICKS` more, so a charge isn't spent on a short hop: at 2 ticks a ring of dueling was rubbed in the Ferox Enclave to skip the 20-tile walk from the pool to the canoe; items are off with `Transports.ITEMS = false` or `exclude = { items = true }` (or an item's name). The player's house teleports are left out, the Wilderness follows the rule under `Transports.choose`, and the capes' `Max ...` skill rows are not tested (holding the cape is the proof).

Example:
```luau
local Transports = require("@volcren/transports")

local choice = Transports.choose(here, goal)
if choice and choice.kind == "item" then
	print(Transports.use(choice))
end
```

## Transports.teleport_item

Definition:
```luau
function Transports.teleport_item(name: string): (boolean, boolean?)
```
Uses the teleport item of the data's row called `name` ("Ring of dueling: Ferox Enclave"), held or worn, without planning, and waits to land, as `Transports.use_item` does. For a script that wants one trip rather than the fastest one. When several rows share the name (one per tier of the Fremennik sea boots), the row whose item is held is used. False when the data has no such row or the trip didn't work; the second result is true when trying again is pointless (no such row, the item isn't held, the destination isn't offered).

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.teleport_item("Ring of dueling: Ferox Enclave"))
```

## Transports.teleport_spell

Definition:
```luau
function Transports.teleport_spell(name: string): (boolean, boolean?)
```
Casts the teleport spell of the data's row called `name` ("Varrock Teleport", "Camelot Teleport: Seers'"), without planning, and waits to land, as `Transports.cast` does. The spell's own checks are the game's: `Magic.can_cast` decides, so hold the runes and be on its spellbook first. False when the data has no such row or the cast didn't work; the second result is true when trying again is pointless (no such row, a slow cast that never started).

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.teleport_spell("Varrock Teleport"))
```

## Transports.whistle

Definition:
```luau
function Transports.whistle(choice: Choice): (boolean, boolean?)
```
Takes a trip with a quetzal whistle (`kind = "quetzal_whistle"`; the data's `quetzal_whistle`), then waits `ITEM_TIMEOUT_MS` to land. When `Quetzal.recharge_due`, it recharges first (`Quetzal.recharge`, which ends at the Hunter Guild) and returns true without flying: the player has moved, so `choice` no longer fits, and `Walker.walk` plans again from there, which takes another flight only when the goal isn't near the guild. A failed recharge flies on what's left, unless it already ended at the guild and that is where the flight was going. When `choice.option` is the game's last site (`Quetzal.is_last`) it mostly uses `Quetzal.signal_last`, with the same chance as an item's submenu (`ITEM_SUBMENU_BASE` plus the rest weighted by `Biometrics.CHOOSEOPTION`); otherwise `Quetzal.signal` opens the whistle's map and `Quetzal.select` picks the site. A site whose landing site isn't built (`Quetzal.is_built`) is left out. The second result is true when the whistle did nothing, which is what an empty one does, so trying again is pointless.

The whistle is priced like a consumable item, so Renu wins when one is close and the whistle wins from far away. It is one of the `items` for `exclude` and `Transports.ITEMS`, and "Quetzal whistle" is its name. Every site shares one failure, so an empty whistle is tried once per `RETRY_AFTER_MS`, not once per site. The charges can't be read from the game's variables, so the chooser doesn't know a whistle is empty until it refuses.

## Transports.minigame

Definition:
```luau
function Transports.minigame(choice: Choice): (boolean, boolean?)
```
Takes a minigame teleport (`kind = "minigame"`; the data's `teleportation_minigames`), by the spell's list or the Grouping view (`Minigames.teleport`), then waits to land like a slow cast: the row's duration plus `SLOW_CAST_SLACK_MS`, with `SLOW_CAST_START_MS` to start animating. `choice.spell` is the activity and `choice.option` the rat pit. The second result is true when the cast never started.

The rows' `888@20` is the 20 minute cooldown: varp 888 keeps the Unix minute of the last one that finished, seen equal to the clock after one was cast. Clan Wars and Last Man Standing land at Ferox Enclave, inside the Wilderness, so they follow the rule under `Transports.choose`. `exclude = { minigames = true }` turns them all off, and `exclude = { ["Castle Wars"] = true }` one of them.

## Transports.scroll_book

Definition:
```luau
function Transports.scroll_book(choice: Choice): (boolean, boolean?)
```
Takes a trip with a scroll from the master scroll book (`kind = "scroll_book"`; the book's rows of the data's `teleportation_items`): `Scrollbook.open` opens the book and `Scrollbook.select` activates `choice.option`, then it waits `ITEM_TIMEOUT_MS` to land. The second result is true when the book didn't open, so trying again is pointless.

The rows check how many are held from the game's varbits, so a scroll with none held is never chosen. The book counts as an item: `exclude = { items = true }` or `exclude = { ["Master scroll book"] = true }` turns it off, and each trip is priced like a consumable (`ITEM_CHARGE_TICKS`). What a scroll is worth in coins isn't weighed.

## Transports.use

Definition:
```luau
function Transports.use(choice: Choice): boolean
```
Uses the chosen transport, whatever its kind: up to `ATTEMPTS` (3) tries with `RETRY_PAUSE_MS` between. A trip that landed late counts as done rather than being tried again, so a retry never spends a second charge. If every try fails, or a runner says trying again is pointless, it is marked failed for `RETRY_AFTER_MS` (5 minutes) and the next plan leaves it out; this then returns false. True when one worked.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.use(choice)
```

## Transports.pass

Definition:
```luau
function Transports.pass(choice: Choice): boolean
```
Goes through the chosen gate or barrier: walks to the tile before it, clicks the object between the two tiles by name (the object changes with quest progress: `Pay-toll(2-Ecto)` before it, `Pass` after) and waits to be on the other side. False when it didn't work; `Transports.use` then decides what to do.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.pass(choice)
```

## Transports.pull

Definition:
```luau
function Transports.pull(choice: Choice): boolean
```
Pulls the chosen lever (`teleportation_levers.tsv`): walks to the tile the row gives (`LEVER_OBJECT_NEAR` tiles around it), clicks the option the row's menu column names on the object it names, and waits up to `LEVER_TIMEOUT_MS` to land within `LEVER_ARRIVED_NEAR` of the row's destination tile. The wilderness lever names its destination rather than offering `Pull`, so a row is one option: `Ardougne Lever 1815` is the option `Ardougne` on object 1815 and `Pull Lever 1814` is the option `Pull` on object 1814. Levers follow the Wilderness rule under `Transports.choose`, without a level cap, because the wilderness levers have to be pullable from there. False when it didn't work; `Transports.use` then decides what to do.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.pull(choice)
```

## Transports.failed_lately

Definition:
```luau
function Transports.failed_lately(choice: Choice): boolean
```
Whether a choice failed all its attempts in the last `RETRY_AFTER_MS` (5 minutes), so the planner leaves it out.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.failed_lately(choice)
```

## Transports.disembark

Definition:
```luau
function Transports.disembark(to: Tile): boolean
```
Gets off a boat: crosses the gangplank onto the dock at `to`, for at most `CROSS_TIMEOUT_MS`, and waits for the scene to settle. False when it didn't get there.

Example:
```luau
local Transports = require("@volcren/transports")

-- Transports.disembark({ x = 2760, y = 3238, plane = 0 })
```

## Transports.withdrawals

Definition:
```luau
function Transports.withdrawals(from: Tile, goal: Tile | { Tile }, options: Options?): ({ Withdrawal }?, string?)
```
What to take out of the open bank so that a walk from `from` to `goal` can use the best way there, as `{ id, quantity }` in the order first needed; empty when what is held already does, or walking is best. Nil and why when the bank isn't open or can't be read.

With a list of goals it plans each leg from the goal before, and what one leg uses up isn't there for the next, so `{ shop, here }` covers a trip there and back.

It plans like `Walker.walk`, hop by hop up to `Walker.TRANSPORT_HOPS` with `Walker.PREFER_HOUSE` unless `options` says otherwise, calling `Transports.choose` with `options.held` set to everything in the inventory, worn, in the rune pouch and in the bank.

Each hop takes what it is short of from the bank: a teleport item or piece of jewellery, a spell's runes (plain before combination), a fare, the item an `item_on` passage uses, a fairy ring's Dramen or Lunar staff while `Fairyring.needs_staff`, a balloon's log, and an axe for a canoe once a station has said it keeps none. Of the pieces a row allows, the bank's with the fewest charges is taken (by the `(n)` in its name; none counts as unlimited, so it comes last). A spell's runes, a balloon's log and a consumable item are used up before the next hop is planned, except a piece left with charges.

Worn items are never suggested: a staff in the bank doesn't stand in for runes, and a light source that only works worn isn't taken.

The walks between hops count too. Each walk to a hop's start, and the last one to `goal`, is followed climb by climb (`Host.world_route` with the climbs allowed by everything held and banked, up to `WALK_CLIMBS` climbs), and a gated climb on it takes what it asks for: a light source for a dark area, a rope, a grapple. Only lit light sources are taken; an unlit one with a tinderbox isn't lit for the walk.

Example:
```luau
local Bankmain = require("@volcren/bankmain")
local Transports = require("@volcren/transports")
local Walker = require("@volcren/walker")

local goal = { x = 3213, y = 3424, plane = 0 }
local items, why = Transports.withdrawals(Walker.here() :: any, goal)
for _, item in items or {} do
	Bankmain.withdraw(item.id, item.quantity)
end
print(why or `{#(items or {})} to withdraw`)
```

## Transports.buy_for_climb

Definition:
```luau
function Transports.buy_for_climb(from: Host.NavTile, to: Host.NavTile, option: string): boolean
```
Buys the Shantay pass that the gate between two tiles by this menu option asks for, with `Buy-pass` (`Transports.PASS_OPTION`) on the nearest NPC that offers it within the gate's range in `Transports.PASS_GATES`: Shantay at the Al Kharid gate, a Shantay Guard at the Ruins of Unkah gates. `Walker.walk` calls it just before clicking a climb, after `wear_for_climb`. True when no pass is needed: the way doesn't ask for one, the elite Desert Diary is done, or a pass is held.

A pass costs `PASS_COINS` coins and is used up going into the desert; the way out asks for nothing. It needs a free slot unless the coins are exactly `PASS_COINS`. Waits up to `PASS_TIMEOUT_MS` for the pass to show up in the inventory.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.buy_for_climb({ x = 3304, y = 3117, plane = 0 }, { x = 3304, y = 3115, plane = 0 }, "Go-through"))
```

## Transports.return_falcon

Definition:
```luau
function Transports.return_falcon(): boolean
```
Gives a hired falcon and its glove back to Matthias with `Quick-falcon`, which is free and has no dialogue while the glove is worn. True at once when no glove is worn. `Walker.walk` calls it just before clicking a climb: the Piscatoris falconry pen's stile refuses anyone wearing the glove ("I should return the glove I borrowed from the falconer before leaving."). Teleporting out takes the glove off by itself. The gloves, weapon and shield the falcon replaced stay in the inventory, and gloves can't go on while the glove is worn.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.return_falcon())
```

## Transports.locked_guard

Definition:
```luau
function Transports.locked_guard(from: Tile, to: Tile): string?
```
The guard row's menu (`Talk-to Haris 7985`) when the step from `from` to `to`, straight or diagonal, goes onto a tile behind a guard who hasn't let this account in yet (`Transports.locked_guard_at`), from one that isn't, else nil.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.locked_guard({ x = 2482, y = 2875, plane = 0 }, { x = 2482, y = 2876, plane = 0 }))
```

## Transports.talk_to_guard

Definition:
```luau
function Transports.talk_to_guard(menu: string): boolean
```
Talks to the guard of that row, within `GUARD_RANGE` tiles, picks its `option` and continues the dialogue until its varbit reads `open`. True at once when it already does. A dialogue already open (his "Hey!" after a push back) is continued first. False when the guard isn't near, offers something else, or the dialogue ends or `GUARD_TIMEOUT_MS` passes without letting you in. After `GUARD_ATTEMPTS` (5) failures in a run the guard is shut for the rest of it: his rows aren't allowed, his varbit no longer counts as open, so the area behind him has no way on foot and every walk into it fails at once instead of trying him again.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.talk_to_guard("Talk-to Haris 7985"))
```

## Transports.locked_guard_at

Definition:
```luau
function Transports.locked_guard_at(tile: Tile): string?
```
The guard row's menu when `tile` is one of the tiles a guard in `Transports.GUARDS` pushes the player back from and he hasn't let this account in yet, else nil. The server lets the player onto that tile for a moment before the push.

Example:
```luau
local Transports = require("@volcren/transports")

print(Transports.locked_guard_at({ x = 2482, y = 2876, plane = 0 }))
```
