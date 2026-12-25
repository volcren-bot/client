--!strict

export type Colour = "b" | "g"

export type Placed = { [string]: Colour }

export type Streams = {
	order: string,
	complete: boolean,
	placed: Placed?,
	last: number,
	usable: boolean,
}

local COUNT = 6
local LONGEST_STEP_MS = 1100

local Streams = { COUNT = COUNT }

function Streams.new(): Streams
	return { order = "", complete = false, placed = nil, last = 0, usable = false }
end

local function appeared(before: Placed, now: Placed): { Colour }
	local found: { Colour } = {}
	for tile, colour in now do
		if before[tile] ~= colour then
			table.insert(found, colour)
		end
	end
	return found
end

local function balanced(order: string): boolean
	local _, blue = string.gsub(order, "b", "")
	return #order == COUNT and blue * 2 == COUNT
end

function Streams.see(streams: Streams, time: number, placed: Placed): boolean
	if streams.complete then
		return false
	end
	local before = streams.placed
	streams.placed = placed
	if before == nil then
		streams.last = time
		return false
	end
	if time - streams.last > LONGEST_STEP_MS then
		streams.order = ""
		streams.usable = true
	end
	local new = appeared(before, placed)
	if #new == 0 then
		return false
	end
	streams.last = time
	if #new > 1 then
		streams.usable = false
	end
	if not streams.usable then
		streams.order = ""
		return false
	end
	streams.order ..= new[1]
	if #streams.order < COUNT then
		return false
	end
	if balanced(streams.order) then
		streams.complete = true
		return true
	end
	streams.order = ""
	streams.usable = false
	return false
end

return Streams
