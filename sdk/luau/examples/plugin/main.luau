--!strict
local Host = require("@volcren/host")
local Plugin = require("@volcren/plugin")

local MODES = { "Off", "Slow", "Fast" }

local presses = 0
local ticked = true
local mode = 2
local level = 40
local free_slots = 28

local function count_free_slots()
	local free = 28
	for _, slot in Host.item_container(93) or {} do
		if slot.id > 0 then
			free -= 1
		end
	end
	free_slots = free
end

return Plugin.new({
	update = count_free_slots,
	draw = function(panel)
		panel:header("From the game")
		panel:value("Free inventory slots", free_slots)
		panel:value("Game tick", Host.game_state().tick_count or "?")
		panel:header("Controls")
		panel:value("Presses", presses)
		panel:button("Press me", function()
			presses += 1
		end)
		panel:checkbox("Show the level", ticked, function(on)
			ticked = on
		end)
		panel:gap(4)
		panel:dropdown("Mode", MODES, mode, function(selected)
			mode = selected
		end)
		if ticked then
			panel:value("Level", level)
			panel:slider("Level", 0, 100, level, function(value)
				level = value
			end)
		end
		panel:label(`Mode {MODES[mode]}`, { font = "small", color = 0x00ff00, centered = true })
	end,
})
