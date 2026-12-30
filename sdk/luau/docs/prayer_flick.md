# PrayerFlick

Flicks prayers while the script waits: the quick prayers through the orb, every tick or only for attacks (`wait_while`), or a protection prayer and offensive prayers apart in the prayer tab (`tab_while`). The rest of this introduction is about the orb. Call `wait_while` where the script only fights or waits; everywhere else the prayers are on, so nothing else in the script has to know about flicking.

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
PrayerFlick.TAB_LAST_MS = 400
PrayerFlick.LANDS_MS = 700
PrayerFlick.LOOK_AHEAD_TICKS = 4
PrayerFlick.PROTECTION = { "protect_from_magic", "protect_from_missiles", "protect_from_melee" }
```
- `BURST_TICKS`, `REST_TICKS`: ticks of flicking every tick between rests, and ticks a rest lasts.
- `OFFSETS_MS`: how much later in the tick to click off and on, tried in turn after `MAX_MISSES` missed ticks. Both clicks have to reach the server within one of its ticks, and which moment does that depends on the ping. The one that works is kept for the run.
- `MAX_MISSES`, `PAUSE_TICKS`: missed ticks before the next moment is tried or, once all of them missed, before the prayers are left on, and for how many ticks.
- `CHECK_MS`: how often `wait_while` and `tab_while` call their condition.
- `TAB_LAST_MS`: how late in a tick `tab_while` still starts a click. A later one wouldn't reach the server in time, so it's planned again on the next tick.
- `LANDS_MS`: how long `tab_while` trusts its own click before it reads the prayer again. A click late in a tick only shows up on the second tick after it; clicking again before that would undo it.
- `LOOK_AHEAD_TICKS`: how many ticks ahead `tab_while` asks `defence` for the prayer to leave on.
- `PROTECTION`: the prayers `tab_while` turns off when `defence` asks for none.

## Types

Definition:
```luau
export type Mode = "one_tick" | "lazy"
export type Options = {
	mode: (Mode | (() -> Mode))?,
	attack: boolean?,
	defence: boolean?,
	rest: boolean?,
	hold: ((tick: number) -> boolean)?,
	late: (() -> boolean)?,
	interrupt: (() -> boolean)?,
}
```
- `mode`: `"one_tick"` by default. A function is asked every tick, for a script that changes with the number of attackers.
- `attack`, `defence`: what `"lazy"` turns the prayers on for, your attacks and the attacks on you. Both by default; at least one has to stay on.
- `rest`: false never rests from `"one_tick"`.
- `hold`: asked with the current tick on every tick that would be flicked with `"one_tick"`; returning true leaves the prayers on for it. A flick whose two clicks fall either side of a tick leaves that tick unprotected, so hold through the ticks a known attack lands on when its damage costs more than the prayer.
- `late`: asked on every tick that is flicked with `"one_tick"`; returning true turns the prayers back on one tick late, for deliberate mistakes. An attack that lands in between isn't blocked, so only slip when there are hitpoints to spare.
- `interrupt`: asked about every 20 ms, for an attack that has to be dodged now. Once it returns true the mouse is free at once, but the prayers may be off: turn them back on after the dodge. Like `condition`, it should only read the game.

Definition:
```luau
export type TabOptions = {
	defence: ((tick: number) -> Prayer.PrayerRef?)?,
	attack: (Prayer.PrayerRef | { Prayer.PrayerRef })?,
	late: ((on: boolean) -> boolean)?,
	interrupt: (() -> boolean)?,
}
```
- `defence`: the protection prayer that has to be on for the attacks of that tick, nil for none. Asked once a tick, about the next one. Left out, the protection prayers aren't touched.
- `attack`: the prayers that are on only for your own attacks. Left out, they aren't touched.
- `late`: asked each time an offensive prayer is about to be turned on or off (`on`); returning true makes that click one tick late, for deliberate mistakes.
- `interrupt`: as in `Options`; the prayers stay as they are.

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

## PrayerFlick.tab_while

Definition:
```luau
function PrayerFlick.tab_while(condition: () -> boolean, options: TabOptions): boolean
```
Flicks lazily in the prayer tab, which it opens, for as long as `condition` returns true. Unlike the orb it can switch between protection prayers and time them apart from the offensive ones. The script has to know when it's attacked: `defence` gets a tick and says what to be protected from. Your own attacks are timed as in `wait_while`, and the offensive prayers stay on until their rhythm is known.

When several prayers change on the same tick, the protection prayer is clicked first, then the offensive ones, then whatever goes off. Clicks that don't fit in the tick are left out, so protection wins. After `MAX_MISSES` clicks without effect the prayers stay on for `PAUSE_TICKS`.

Returns true once `condition` is false or `interrupt` is true, and false when the prayer points ran out, the tab didn't open or the player is gone. When `condition` ends it, the offensive prayers and the protection prayer needed next (or the last one) are turned on and left on for whatever the script does next. After an `interrupt` the mouse is free at once and the prayers stay as they are: turn them on once the dodge is clicked.

Example:
```luau
local Player = require("@volcren/player")
local PrayerFlick = require("@volcren/prayer_flick")

local last_attack, speed = 0, 4

PrayerFlick.tab_while(Player.in_combat, {
	attack = "Piety",
	defence = function(tick: number): string?
		return if tick >= last_attack + speed then "Protect from Melee" else nil
	end,
})
```

## PrayerFlick.is_on

Definition:
```luau
function PrayerFlick.is_on(prayer: Prayer.PrayerRef): boolean
```
Whether the prayer is on once the last clicks of `tab_while` have landed. Ask this instead of `Prayer.is_on` right after it, or a prayer that is just turning on gets clicked off again.

Example:
```luau
if not PrayerFlick.is_on("Protect from Melee") then
	Prayer.set("Protect from Melee", true)
end
```
