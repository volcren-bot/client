local GameState = require("@volcren/game_state")
local Host = require("@volcren/host")
local LoginWorldSwitcher = require("@volcren/login_world_switcher")
local WorldSwitcher = require("@volcren/worldswitcher")

local arrived = if Host.game_state().game_state == GameState.LOGGED_IN
	then WorldSwitcher.switch(WORLD)
	else LoginWorldSwitcher.switch(WORLD)
if not arrived then
	print(`Couldn't hop to world {WORLD}.`)
end
