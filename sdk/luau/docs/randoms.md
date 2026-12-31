# Randoms

Handles random events: NPCs that appear next to the player and try to interact. An NPC counts only when its `interacting_player` is your own player index. Scripts usually register [`Tasks.handle_randoms`](antiban_tasks.md#taskshandle_randoms) rather than calling this directly. To support an event, add its NPC id to `Randoms.HANDLERS`.

```luau
local Randoms = require("@volcren/randoms")
```

Handled events:

- **Genie** and **Count Check** (on land or underwater): `Talk-to`, continue any dialogue, wait for the lamp, then `use_lamps`.
- **Certers** (Niles, Miles, Giles): open the quiz and answer it with `Certer.solve`; if no answer fits, it is closed unanswered and logged.
- **Dunce**: accept the exam (`SurpriseExam.accept`); `handle` finishes an exam already under way first (`SurpriseExam.complete`), then `use_lamps` on the Book of Knowledge.
- **Flippa** (pinball): accept the game (`Pinball.accept`), tag the lit post until the score is 10, then leave by the cave exit; `handle` finishes a game already under way first (`Pinball.complete`).
- **Pillory Guard**: go quietly (`Pillory.accept`) and pick the key that fits each lock; `handle` finishes a pillory already under way first (`Pillory.complete`).
- **Drunken Dwarf**: `Dismiss` with a `DISMISS_CHANCE` biometric chance, otherwise ignore him. The choice holds for about `DECISION_MS` (between `DECISION_MIN_MS` and `DECISION_MAX_MS`) so a dwarf who keeps following isn't re-rolled on every check; while ignored, `find` skips him. The choice lives for the run only.

Lamps can't be banked, so lamp events always spend them on the skill set in the game's Account Settings panel. Spending one can fail, so `handle` tries again on every later call while a lamp in `REWARDS` is held. `handle` has only run against a stubbed game; events can't be triggered on demand.

## Constants

Definition:

```luau
Randoms.GENIE = 326
Randoms.GENIE_LAMP = 2528
Randoms.REWARDS = { Randoms.GENIE_LAMP, "Book of Knowledge" } :: { number | string }
Randoms.GENIE_OPTION = "Talk-to"
Randoms.NILES = 5436
Randoms.MILES = 5437
Randoms.GILES = 5438
Randoms.COUNT_CHECK = 12551
Randoms.COUNT_CHECK_UNDERWATER = 12552
Randoms.DRUNKEN_DWARF = 322
Randoms.DISMISS_OPTION = "Dismiss"
Randoms.DISMISS_CHANCE = 0.7
Randoms.DECISION_MS = 180000
Randoms.DECISION_MIN_MS = 150000
Randoms.DECISION_MAX_MS = 240000
Randoms.GENIE_TIMEOUT_MS = 8000
Randoms.GENIE_SETTLE_MS = 600
Randoms.POLL_MS = 100
Randoms.LAMP_WAIT_MS = 3000
Randoms.LAMP_ATTEMPTS = 3
Randoms.LAMP_RETRY_MS = 200
```

NPC and item ids; the lamps events give; the Drunken Dwarf's dismiss option, the chance to dismiss rather than ignore him, and how long that choice holds; the lamp timeout and settle time after it arrives, for the genie and Count Check alike; the poll interval; the wait for a lamp to appear or leave the inventory; consecutive failed tries before a lamp is kept until the next check; and the pause between those tries.

Example:

```luau
print(Randoms.GENIE)
```

## Randoms.HANDLERS

Definition:

```luau
export type Handler = (npc: Npc) -> boolean
Randoms.HANDLERS: { [number]: Handler }
```

Event handlers by NPC id. A handler returns true when the event was dealt with.

Example:

```luau
Randoms.HANDLERS[1234] = function(npc)
	return Npcs.interact(npc, "Dismiss")
end
```

## Randoms.LAMP_EVENTS

Definition:

```luau
Randoms.LAMP_EVENTS: { [number]: boolean }
```

NPC ids whose reward is a lamp (genie, Count Check, Dunce). `handle` runs `use_lamps` after one is dealt with.

Example:

```luau
print(Randoms.LAMP_EVENTS[Randoms.GENIE])
```

## Randoms.find

Definition:

```luau
function Randoms.find(): Npc?
```

The first known event NPC interacting with you, or nil, skipping one `handle` chose to ignore. One NPC read; cheap to call often.

Example:

```luau
local npc = Randoms.find()
```

## Randoms.handle

Definition:

```luau
function Randoms.handle(): boolean
```

Finishes an exam, a pinball game or a pillory in progress, or handles the event interacting with you, spending lamps afterwards for lamp events. With no event, spends a lamp in `REWARDS` still held from an earlier one. Returns true when an event or a held lamp was dealt with, including a Drunken Dwarf it chose to ignore.

Example:

```luau
Randoms.handle()
```

## Randoms.lamp_skill

Definition:

```luau
function Randoms.lamp_skill(): Stats.SkillName?
```

The skill set for lamps in the game's Account Settings panel, Herblore when the account has none set. Nil (and logged) when unknown.

Example:

```luau
print(Randoms.lamp_skill())
```

## Randoms.use_lamps

Definition:

```luau
function Randoms.use_lamps(): boolean
```

Waits up to `LAMP_WAIT_MS` for a lamp (any of `Lamp.NAMES`), then spends every one held on `lamp_skill`, waiting for each to leave the inventory. Returns true when none is left; false when no skill is known or one failed `LAMP_ATTEMPTS` times in a row.

Example:

```luau
if not Randoms.use_lamps() then
	print("a lamp is still held")
end
```
