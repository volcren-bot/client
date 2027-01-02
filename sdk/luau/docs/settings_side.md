# SettingsSide

The settings side panel: the game client layout, switched from the Display settings' dropdown, and PK skull prevention and the player and NPC 'Attack' options, switched from the Controls settings.

```luau
local SettingsSide = require("@volcren/settings_side")
```

## Constants

Definition:
```luau
export type Layout = "fixed" | "resizable_classic" | "resizable_modern"
export type AttackOption = "depends_on_level" | "right_click" | "left_click" | "hidden" | "clanmates_right_click"

SettingsSide.GROUP = 116
SettingsSide.TITLE = 2
SettingsSide.CONTROLS_TAB = 58
SettingsSide.DISPLAY_TAB = 67
SettingsSide.SKULL_PREVENTION = 5
SettingsSide.LAYOUT_DROPDOWN = 27
SettingsSide.LAYOUT_LIST = 40
SettingsSide.CONTROLS_TITLE = "Controls Settings"
SettingsSide.DISPLAY_TITLE = "Display Settings"
SettingsSide.SKULL_PREVENTION_VARBIT = 13131
SettingsSide.PLAYER_ATTACK_DROPDOWN = 6
SettingsSide.NPC_ATTACK_DROPDOWN = 7
SettingsSide.PLAYER_ATTACK_LIST = 38
SettingsSide.NPC_ATTACK_LIST = 39
SettingsSide.PLAYER_ATTACK_VARP = 1107
SettingsSide.NPC_ATTACK_VARP = 1306

SettingsSide.ROOTS = { fixed = 548, resizable_classic = 161, resizable_modern = 164 }
SettingsSide.LAYOUT_OPTIONS = {
	fixed = "Fixed - Classic layout",
	resizable_classic = "Resizable - Classic layout",
	resizable_modern = "Resizable - Modern layout",
}
SettingsSide.ATTACK_OPTIONS = {
	depends_on_level = "Depends on combat levels",
	right_click = "Always right-click",
	left_click = "Left-click where available",
	hidden = "Hidden",
	clanmates_right_click = "Right-click for clanmates",
}
```
The panel, its title, the Controls and Display tabs, the skull prevention button, the layout dropdown and its option list, the two tabs' titles, the varbit that is 1 while skull prevention is on, the player and NPC 'Attack' option dropdowns, their option lists and their varps (0 to 4 in the order of `AttackOption`), each layout's root interface and its option text in the dropdown, and each attack option's text in the dropdowns. Only the player dropdown offers `clanmates_right_click`.

## SettingsSide.is_open

Definition:
```luau
function SettingsSide.is_open(): boolean
```
Whether the settings tab is the open side panel.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

print(SettingsSide.is_open())
```

## SettingsSide.layout

Definition:
```luau
function SettingsSide.layout(): Layout?
```
The current layout, read from the root interface; nil when logged out or the root is none of the three.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

print(SettingsSide.layout()) -- resizable_classic
```

## SettingsSide.open_display

Definition:
```luau
function SettingsSide.open_display(): boolean
```
Opens the settings tab and its Display settings, true at once when already shown. False when either doesn't open.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

SettingsSide.open_display()
```

## SettingsSide.set_layout

Definition:
```luau
function SettingsSide.set_layout(layout: Layout): boolean
```
Switches the client to `layout` through the Display settings' dropdown and waits for the new root interface; true at once when already in it. Leaves the settings tab open.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

if SettingsSide.layout() ~= "fixed" then
	SettingsSide.set_layout("fixed")
end
```

## SettingsSide.prevents_skull

Definition:
```luau
function SettingsSide.prevents_skull(): boolean?
```
Whether PK skull prevention is on, which stops attacks on players that would give you a skull. Read from the varbit, so the tab can be closed; nil when it can't be read.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

print(SettingsSide.prevents_skull())
```

## SettingsSide.set_skull_prevention

Definition:
```luau
function SettingsSide.set_skull_prevention(on: boolean): boolean
```
Turns PK skull prevention on or off in the Controls settings and waits for it to change; true at once when already so. Leaves the settings tab open.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

SettingsSide.set_skull_prevention(true)
```

## SettingsSide.player_attack_option

Definition:
```luau
function SettingsSide.player_attack_option(): AttackOption?
```
The player 'Attack' options: when attacking a player is the left-click option. Read from the varp, so the tab can be closed; nil when it can't be read.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

print(SettingsSide.player_attack_option()) -- right_click
```

## SettingsSide.npc_attack_option

Definition:
```luau
function SettingsSide.npc_attack_option(): AttackOption?
```
The NPC 'Attack' options: when attacking an NPC is the left-click option, and with `hidden` that NPCs offer no Attack at all. Read from the varp, so the tab can be closed; nil when it can't be read.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

print(SettingsSide.npc_attack_option()) -- left_click
```

## SettingsSide.set_player_attack_option

Definition:
```luau
function SettingsSide.set_player_attack_option(choice: AttackOption): boolean
```
Picks `choice` in the Controls settings' player 'Attack' options dropdown and waits for the varp to change; true at once when already set. Leaves the settings tab open.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

SettingsSide.set_player_attack_option("right_click")
```

## SettingsSide.set_npc_attack_option

Definition:
```luau
function SettingsSide.set_npc_attack_option(choice: AttackOption): boolean
```
Picks `choice` in the Controls settings' NPC 'Attack' options dropdown and waits for the varp to change; true at once when already set. False for `clanmates_right_click`, which the NPC dropdown lacks. Leaves the settings tab open.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

SettingsSide.set_npc_attack_option("left_click")
```

## SettingsSide.show_npc_attack

Definition:
```luau
function SettingsSide.show_npc_attack(): boolean
```
Makes NPCs offer Attack again: when the NPC 'Attack' options are `hidden`, switches them to `left_click` and logs it; true at once otherwise. `Npcs.interact` and `Npcs.approach` call it for an Attack option, so call it only before attacking an NPC another way.

Example:
```luau
local SettingsSide = require("@volcren/settings_side")

if SettingsSide.show_npc_attack() then
	print(SettingsSide.npc_attack_option())
end
```
