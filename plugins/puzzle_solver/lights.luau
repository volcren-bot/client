--!strict
local LightBox = require("@volcren/light_box")

type Hover = { time: number, button: number }

export type Lights = {
	lit: number?,
	effects: { [number]: number },
	hovers: { Hover },
	plan: { number }?,
}

local Lights = { ANSWER_MS = 1200 }

function Lights.new(): Lights
	return { lit = nil, effects = {}, hovers = {}, plan = nil }
end

local function pressed(lights: Lights): number?
	local found: number? = nil
	for _, hover in lights.hovers do
		if found and found ~= hover.button then
			return nil
		end
		found = hover.button
	end
	return found
end

function Lights.see(lights: Lights, time: number, lit: number, button: number?)
	while lights.hovers[1] and time - lights.hovers[1].time > Lights.ANSWER_MS do
		table.remove(lights.hovers, 1)
	end
	if button then
		table.insert(lights.hovers, { time = time, button = button })
	end
	local before = lights.lit
	if before == lit then
		return
	end
	lights.lit = lit
	if before then
		local cause = pressed(lights)
		if cause then
			lights.effects[cause] = bit32.bxor(before, lit)
		end
		lights.hovers = {}
	end
	lights.plan = LightBox.plan(lit, lights.effects)
end

function Lights.untried(lights: Lights): { number }
	local untried: { number } = {}
	for button = 1, LightBox.BUTTONS do
		if lights.effects[button] == nil then
			table.insert(untried, button)
		end
	end
	return untried
end

return Lights
