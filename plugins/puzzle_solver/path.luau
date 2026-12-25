--!strict
local PuzzleBox = require("@volcren/puzzle_box")

export type Path = {
	moves: { number },
	start: number,
	positions: { [string]: number },
	at: number,
}

local Path = {}

local function key(board: { number }): string
	return table.concat(board, ",")
end

function Path.new(board: { number }): Path?
	local moves = PuzzleBox.moves(board)
	if moves == nil then
		return nil
	end
	local positions = { [key(board)] = 0 }
	local after = board
	for index, cell in moves do
		local next_board = PuzzleBox.slide(after, cell)
		if next_board == nil then
			return nil
		end
		after = next_board
		positions[key(after)] = index
	end
	local start = (table.find(board, PuzzleBox.BLANK) :: number) - 1
	return { moves = moves, start = start, positions = positions, at = 0 }
end

function Path.follow(path: Path, board: { number }): boolean
	local at = path.positions[key(board)]
	if at == nil then
		return false
	end
	path.at = at
	return true
end

function Path.left(path: Path): number
	return #path.moves - path.at
end

function Path.gaps(path: Path, count: number): { number }
	local gaps = { path.moves[path.at] or path.start }
	for index = path.at + 1, math.min(path.at + count, #path.moves) do
		table.insert(gaps, path.moves[index])
	end
	return gaps
end

return Path
