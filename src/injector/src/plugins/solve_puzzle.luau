--!strict
local LightBox = require("@volcren/light_box")
local PuzzleBox = require("@volcren/puzzle_box")
local Walker = require("@volcren/walker")

local function solve_light_box()
	local lights = LightBox.state()
	if lights and LightBox.is_solved(lights) then
		print("The light box is already solved.")
		return
	end
	print("Solving the light box.")
	local ok, result = pcall(LightBox.solve)
	if not ok then
		print(`Couldn't solve the light box: {result}`)
	elseif result then
		print("The light box is solved and still open.")
	elseif not LightBox.is_open() then
		print("The light box closed before it was solved.")
	else
		print("The lights stopped changing, so the light box isn't solved.")
	end
end

local function solve_puzzle_box()
	local board = PuzzleBox.state()
	if board and PuzzleBox.is_solved(board) then
		print("The puzzle is already solved.")
		return
	end
	local moves = board and PuzzleBox.moves(board)
	if moves then
		print(`Solving the puzzle in {#moves} moves.`)
	end
	local ok, result = pcall(PuzzleBox.solve)
	if not ok then
		print(`Couldn't solve the puzzle: {result}`)
	elseif result then
		print("The puzzle is solved and still open.")
	elseif not PuzzleBox.is_open() then
		print("The puzzle closed before it was solved.")
	else
		print("The pieces stopped moving, so the puzzle isn't solved.")
	end
end

if Walker.here() == nil then
	print("The player isn't logged in.")
elseif LightBox.is_open() then
	solve_light_box()
elseif PuzzleBox.is_open() then
	solve_puzzle_box()
elseif LightBox.open() then
	solve_light_box()
elseif PuzzleBox.open() then
	solve_puzzle_box()
else
	print("No puzzle is open and no puzzle box or light box in the inventory opened.")
end
