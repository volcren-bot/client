# Slayer

The slayer task, points and streak, and the slayer masters. It reads the variables behind the game's own Slayer Info overlay, so nothing has to be open and no gem is needed.

```luau
local Slayer = require("@volcren/slayer")
```

The variables hold ids. Creature, boss and area names come from the cache's tables `slayer_task` (113), `slayer_task_sublist` (116) and `slayer_area` (115), so a creature added by a game update has its name without a change here. A boss task has the creature 98 for all bosses and the boss itself in a varbit.

The masters are written by hand: ids, NPC ids, tiles and requirements. A quest replaces some of them (Nieve with Steve, Turael with Aya, Mazchna with Achtryn, Duradel with Kuradal); both are one `Master`, found under either name. The leagues-only master is left out.

## Constants

Definition:
```luau
Slayer.MASTER_VARBIT = 4067
Slayer.POINTS_VARBIT = 4068
Slayer.STREAK_VARBIT = 4069
Slayer.WILDERNESS_STREAK_VARBIT = 5617
Slayer.BOSS_VARBIT = 4723

Slayer.BOSS_CREATURE = 98
Slayer.CHOICE_GROUP = 236
Slayer.ASSIGNMENT = "Assignment"
Slayer.ASK = "I need another assignment"

Slayer.NEAR = 4
Slayer.ANSWER_MS = 10000
Slayer.ASSIGN_MS = 20000
Slayer.POLL_MS = 100

Slayer.MASTERS = { Master }
```
- `CHOICE_GROUP`: the window in which Mortimer offers a choice of tasks.
- `ASSIGNMENT`, `ASK`: the NPC option and the dialogue option that ask for a task.
- `NEAR`: how close `visit` walks before it looks for the master.
- `ANSWER_MS`, `ASSIGN_MS`: how long to wait for a master to appear or answer, and for the task after asking.

The task's size, creature, area and assigned amount are varps, listed in [Varps](varps.md).

## Types

Definition:
```luau
export type MasterName = "Turael" | "Spria" | "Mazchna" | "Vannaka" | "Chaeldar" | "Konar" | "Nieve" | "Duradel" | "Krystilia" | "Mortimer"
export type Master = {
	id: number,
	name: MasterName,
	names: { string },
	npcs: { number },
	tile: Host.NavTile,
	combat: number,
	slayer: number,
	quest: string?,
}
export type Task = {
	creature: number,
	name: string,
	left: number,
	assigned: number,
	boss: boolean,
	area: string?,
	master: Master?,
}
```
`names` holds the name of the replacement too. `combat` and `slayer` are the levels the master asks for, `quest` the one needed to reach or use them. In a `Task`, `area` is set only when the master named a place, as Konar does, and only kills there count.

## Slayer.creature_name

Definition:
```luau
function Slayer.creature_name(creature: number): string?
```
The name of a task's creature id, like `Hellhounds` for 31.

Example:
```luau
print(Slayer.creature_name(31))
```

## Slayer.boss_name

Definition:
```luau
function Slayer.boss_name(boss: number): string?
```
The name of a boss task's boss id.

Example:
```luau
print(Slayer.boss_name(20))
```

## Slayer.area_name

Definition:
```luau
function Slayer.area_name(area: number): string?
```
The name of a task's area id, as the overlay shows it.

Example:
```luau
print(Slayer.area_name(2))
```

## Slayer.master

Definition:
```luau
function Slayer.master(name: string): Master?
```
The master called `name`, in any case; a replacement's name finds the same master.

Example:
```luau
local master = Slayer.master("Steve")
print(master and master.name)
```

## Slayer.last_master

Definition:
```luau
function Slayer.last_master(): Master?
```
The master who gave the current or last task. Nil when there was none.

Example:
```luau
local master = Slayer.last_master()
print(master and master.name)
```

## Slayer.remaining

Definition:
```luau
function Slayer.remaining(): number?
```
How many kills are left, 0 without a task. Nil when it can't be read, so a script can tell a finished task from an unreadable one.

Example:
```luau
print(Slayer.remaining())
```

## Slayer.task

Definition:
```luau
function Slayer.task(): Task?
```
The current task. Nil without one, or when it can't be read.

Example:
```luau
local task = Slayer.task()
if task then
	print(`{task.left} of {task.assigned} {task.name} left`, task.area)
end
```

## Slayer.points

Definition:
```luau
function Slayer.points(): number?
```
The slayer reward points.

Example:
```luau
print(Slayer.points())
```

## Slayer.streak

Definition:
```luau
function Slayer.streak(): number?
```
Tasks completed in a row. Krystilia's count apart, see `Slayer.wilderness_streak`.

Example:
```luau
print(Slayer.streak())
```

## Slayer.wilderness_streak

Definition:
```luau
function Slayer.wilderness_streak(): number?
```
Krystilia's tasks completed in a row.

Example:
```luau
print(Slayer.wilderness_streak())
```

## Slayer.can_use

Definition:
```luau
function Slayer.can_use(master: Master): (boolean, string?)
```
Whether the player has the combat level, Slayer level and quest the master needs, and what is missing. Mortimer also needs part of Fallen From Grace, which isn't checked.

Example:
```luau
for _, master in ipairs(Slayer.MASTERS) do
	print(master.name, Slayer.can_use(master))
end
```

## Slayer.find

Definition:
```luau
function Slayer.find(master: Master): Host.Npc?
```
The master's NPC when it is in view. It looks by id, since an NPC that a quest replaces has no name of its own.

Example:
```luau
local master = Slayer.master("Nieve")
print(master and Slayer.find(master))
```

## Slayer.visit

Definition:
```luau
function Slayer.visit(master: Master, option: string?): (boolean, string?)
```
Travels to the master and picks `option` on them (`Talk-to` by default; also `Assignment`, `Trade` and `Rewards`). False with the reason when it fails.

Example:
```luau
local master = Slayer.master("Nieve")
if master then
	print(Slayer.visit(master, "Rewards"))
end
```

## Slayer.contact

Definition:
```luau
function Slayer.contact(master: Master): (boolean, string?)
```
Contacts the master with [Astral Contact](astral_contact.md) and waits for the dialogue. False with the reason when the spell can't be cast or the master doesn't answer. Konar and Krystilia only answer once they have been spoken to in person.

Example:
```luau
local master = Slayer.master("Duradel")
if master then
	print(Slayer.contact(master))
end
```

## Slayer.request_task

Definition:
```luau
function Slayer.request_task(master: Master): (Task?, string?)
```
Asks the master for a new task and returns it once the game has assigned it: through Astral Contact when it can be cast, on foot otherwise or when that fails. Nil with the reason when there is still a task, the master can't be used or no task came. It never cancels a task, and it doesn't pick from Mortimer's choice window.

Example:
```luau
local master = Slayer.last_master()
if master and Slayer.remaining() == 0 then
	local task, why = Slayer.request_task(master)
	print(if task then `{task.assigned} {task.name}` else why)
end
```
