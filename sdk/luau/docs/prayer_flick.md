# PrayerFlick

Flicks the quick prayers while the script waits, every tick or only for attacks. Call `wait_while` where the script only fights or waits; everywhere else the prayers are on, so nothing else in the script has to know about flicking.

```luau
local PrayerFlick = require("@volcren/prayer_flick")
```

A prayer drains nothing on the tick it turns on, and what counts for an attack is whether it was on when that tick started. Two ways follow from that:

- `"one_tick"`: turns the prayers off and on again within every tick. They're on for every attack and drain almost nothing, however many NPCs attack, for two clicks a tick.
- `"lazy"`: turns them on only for the ticks with an attack in them, yours, theirs or both. Fewer clicks, but ticks in a row with an attack in each leave the prayers on and drain, so it suits one attacker.

The orb switches every quick prayer at once, so set them first (`PrayerLayout.set_quick`), and leave out prayers such as Preserve and Rapid Heal that only work while they stay on.

While flicking every tick it rests now and then: for a short spell it flicks lazily for both your attacks and theirs, then goes back to every tick.

Lazy flicking learns the rhythm as it goes. Your attack animation is the one that plays on a tick that gives combat experience. An NPC's is the one that plays when you're hit or block and aren't attacking. The attack speed is the shortest gap between two attacks that was seen twice (a single one can be an attack that came late), kept per weapon and per NPC id for the run. Whenever it doesn't know when an attack comes (a new attacker, one that's late, speeds over 8 ticks) the prayers stay on. It times the attack animation, so it doesn't suit monsters that check prayers later than that.

Clicks that keep missing their tick move to another moment in it. When every moment misses, as on an unsteady connection, the prayers stay on for a while before it tries again.

## Constants

Definition:
```luau
export type Range = { mode: number, min: number, max: number }

PrayerFlick.BURST_TICKS = { mode = 120, min = 60, max = 250 }
PrayerFlick.REST_TICKS = { mode = 30, min = 12, max = 60 }
PrayerFlick.PAUSE_TICKS = { mode = 50, min = 30, max = 100 }
PrayerFlick.MAX_MISSES = 3
PrayerFlick.OFFSETS_MS = { 0, 300, 150 }
PrayerFlick.CHECK_MS = 150
```
- `BURST_TICKS`, `REST_TICKS`: ticks of flicking every tick between rests, and ticks a rest lasts.
- `OFFSETS_MS`: how much later in the tick to click off and on, tried in turn after `MAX_MISSES` missed ticks. Both clicks have to reach the server within one of its ticks, and which moment does that depends on the ping. The one that works is kept for the run.
- `MAX_MISSES`, `PAUSE_TICKS`: missed ticks before the next moment is tried or, once all of them missed, before the prayers are left on, and for how many ticks.
- `CHECK_MS`: how often `wait_while` calls its condition.

## Types

Definition:
```luau
export type Mode = "one_tick" | "lazy"
export type Options = {
	mode: (Mode | (() -> Mode))?,
	attack: boolean?,
	defence: boolean?,
	rest: boolean?,
	interrupt: (() -> boolean)?,
}
```
- `mode`: `"one_tick"` by default. A function is asked every tick, for a script that changes with the number of attackers.
- `attack`, `defence`: what `"lazy"` turns the prayers on for, your attacks and the attacks on you. Both by default; at least one has to stay on.
- `rest`: false never rests from `"one_tick"`.
- `interrupt`: asked about every 20 ms, for an attack that has to be dodged now. Once it returns true the mouse is free at once, but the prayers may be off: turn them back on after the dodge. Like `condition`, it should only read the game.

## PrayerFlick.wait_while

Definition:
```luau
function PrayerFlick.wait_while(condition: () -> boolean, options: Options?): boolean
```
Turns the quick prayers on, then flicks for as long as `condition` returns true. Returns true with the prayers on, up to about a tick later when they were off; false when they couldn't be turned on, the prayer points ran out or the player is gone. After an `interrupt` it returns whether the quick prayers are on. The mouse stays on the orb meanwhile and clicks in the background, so `condition` should only read the game: input in it cancels clicks halfway. In it, `Prayer.is_quick_active` and `PrayerLayout.is_active` can be false.

Example:
```luau
local Player = require("@volcren/player")
local PrayerFlick = require("@volcren/prayer_flick")

PrayerFlick.wait_while(function()
	local hitpoints = Player.hitpoints()
	return Player.in_combat() and hitpoints ~= nil and hitpoints > 40
end)

PrayerFlick.wait_while(Player.in_combat, { mode = "lazy", defence = false })
```
