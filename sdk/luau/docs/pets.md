# Pets

Reports a pet the account gets during the run through [Notify](notify.md). The trigger is the game's own message, which only a new pet causes: a follower or a pet in the inventory also changes when the user banks, drops, picks up or recolours one they already had. Only game messages count, so a player typing the same text is ignored. A pet the account already owns gives a different message and isn't reported.

The message doesn't name the pet, so the script says which ones its current activity can give. List every id under `announcements.uniques` in the script's `manifest.json` too, or the pet reaches the user's webhook but not the VOLCREN Discord.

```luau
local Pets = require("@volcren/pets")
```

## Pets.expect

Definition:
```luau
function Pets.expect(...: number)
```
Sets the item ids of the pets that can come next, most likely first, replacing the earlier ones. Call it once before the main loop, and again right before each activity that gives a different pet: it first runs `Pets.check`, so a pet from the previous activity is still reported as that one. Keep the last list during an activity that gives none, as the message can arrive late. Messages from before the first call are never reported.

Example:
```luau
local Pets = require("@volcren/pets")

Pets.expect(13323, 13324)
```

## Pets.check

Definition:
```luau
function Pets.check(): number?
```
Reports a pet received since the last call and returns its id, or nil. Call it in the main loop after each step. A pet that went to the inventory is matched to the expected id that appeared there; one that follows the player is taken to be the first expected id.

Example:
```luau
local Host = require("@volcren/host")
local Pets = require("@volcren/pets")

Pets.expect(20661)
while true do
	Pets.check()
	Host.sleep(100)
end
```
