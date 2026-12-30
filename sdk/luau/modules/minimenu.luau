--!strict
local Host = require("@volcren/host")
local menu = Host.menu
local menu_click = Host.menu_click
local menu_open = Host.menu_open
local sleep = Host.sleep
local connection = Host.connection
local time = Host.time
type MenuEntry = Host.MenuEntry
type MenuClick = Host.MenuClick
local Geometry = require("@volcren/geometry")
local Keyboard = require("@volcren/keyboard")
local Log = require("@volcren/log")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")

local Minimenu = {}

export type Target = string | (MenuEntry) -> boolean

Minimenu.MARGIN = 40

function Minimenu.swaps(alt: boolean?): { Host.EntrySwap }
	local held = Host.entry_swaps()
	if held == nil then
		return {}
	end
	return if alt then held.alt else held.swaps
end

local function untagged(text: string): string
	return (string.gsub(text, "<[^>]*>", ""))
end

local function subject_name(target: string): string
	local name = untagged(target)
	local level = string.find(name, "(level-", 1, true)
	if level ~= nil then
		name = string.sub(name, 1, level - 1)
	end
	return (string.gsub(name, "^%s*(.-)%s*$", "%1"))
end

local function glob(pattern: string, text: string): boolean
	local p, t = string.lower(pattern), string.lower(untagged(text))
	local pi, ti = 1, 1
	local star, from = nil :: number?, 0
	while ti <= #t do
		local c = string.sub(p, pi, pi)
		if c == "*" then
			pi += 1
			star, from = pi, ti
		elseif c ~= "" and c == string.sub(t, ti, ti) then
			pi += 1
			ti += 1
		elseif star ~= nil then
			from += 1
			pi, ti = star, from
		else
			return false
		end
	end
	return string.find(string.sub(p, pi), "^%**$") ~= nil
end

function Minimenu.swap_for(target: string, id: number?, alt: boolean?): Host.EntrySwap?
	local name = subject_name(target)
	for _, swap in Minimenu.swaps(alt) do
		local keyed = if swap.id ~= nil then swap.id == id else glob(swap.target, name)
		if keyed and #swap.path == 0 then
			return swap
		end
	end
	return nil
end

function Minimenu.left_click(alt: boolean?): MenuEntry?
	local entries = if alt then Host.menu_shift() else menu()
	local top = entries and entries[1]
	if alt and top and Minimenu.swap_for(top.target, top.id, true) == nil then
		return nil
	end
	return top
end

function Minimenu.entries(): { MenuEntry }?
	return menu()
end

function Minimenu.first_entry(except: { string }): MenuEntry?
	for _, entry in ipairs(menu() or {}) do
		if table.find(except, entry.option) == nil then
			return entry
		end
	end
	return nil
end

function Minimenu.wait_entry(except: { string }, timeout_ms: number, poll_ms: number): MenuEntry?
	local deadline = time() + timeout_ms
	while true do
		local entry = Minimenu.first_entry(except)
		if entry ~= nil then
			return entry
		end
		if time() >= deadline then
			return nil
		end
		sleep(poll_ms)
	end
end

function Minimenu.text(entry: MenuEntry): string
	return if entry.target ~= "" then `{entry.option} {entry.target}` else entry.option
end

function Minimenu.uptext(): string?
	local entries = menu()
	if entries == nil then
		return nil
	end
	return if entries[1] then Minimenu.text(entries[1]) else ""
end

function Minimenu.matches(entry: MenuEntry, option: string, target: Target?): boolean
	if string.lower(entry.option) ~= string.lower(option) then
		return false
	end
	if type(target) == "function" then
		return target(entry)
	end
	return target == nil or string.find(string.lower(entry.target), string.lower(target), 1, true) ~= nil
end

function Minimenu.find(option: string, target: Target?): (number?, { MenuEntry }?)
	local entries = menu()
	if entries == nil then
		return nil, nil
	end
	for i, entry in ipairs(entries) do
		if Minimenu.matches(entry, option, target) then
			return i, entries
		end
	end
	return nil, entries
end

function Minimenu.has(option: string, target: Target?): boolean
	return (Minimenu.find(option, target)) ~= nil
end

type Level = {
	x: number,
	y: number,
	width: number,
	height: number,
	rows: Host.MenuRect,
	row_height: number,
	scroll: number,
	margin: number,
}

local function layout(): (Host.MenuLayout?, number?)
	local menu = Host.menu_layout()
	if menu == nil then
		return nil, nil
	end
	local state = Host.game_state()
	return menu, state.ui_scale or 1
end

local function level_layout(level: number?): (Level?, number?)
	local menu, scale = layout()
	if menu == nil or scale == nil then
		return nil, nil
	end
	local n = level or 0
	if n == 0 then
		return menu :: any, scale
	end
	local sub = menu.submenus[n]
	if sub == nil then
		return nil, nil
	end
	return sub :: any, scale
end

local function row_of(menu: Level, scale: number, index: number): Geometry.Box?
	local rows = menu.rows
	local top = rows.y + menu.row_height * (index - 1) - menu.scroll
	if top < rows.y or top + menu.row_height > rows.y + rows.height then
		return nil
	end
	local half = 12
	local mouse = Mouse.position()
	local x = math.clamp(
		if mouse then mouse.x / scale else rows.x + rows.width / 2,
		rows.x + half,
		rows.x + rows.width - half
	)
	return Geometry.Box.new(
		(x - half) * scale,
		(top + 3) * scale,
		(x + half) * scale,
		(top + menu.row_height - 3) * scale
	)
end

function Minimenu.row(index: number, level: number?): Geometry.Box?
	local menu, scale = level_layout(level)
	if menu == nil or scale == nil then
		return nil
	end
	return row_of(menu, scale, index)
end

function Minimenu.select(option: string, target: Target?): boolean
	local at = Mouse.position()
	if at == nil then
		return false
	end
	local index, entries = Minimenu.find(option, target)
	if entries == nil or index == nil then
		return false
	end
	Mouse.click(at, "right")
	Random.sleep(80, 200)
	local opened = Host.time()
	while not Minimenu.is_open() and Host.time() - opened < 1500 do
		Host.sleep(40)
	end
	index, entries = Minimenu.find(option, target)
	if entries == nil then
		return false
	end
	local choice = index or #entries
	local row = Minimenu.row(choice)
	if row == nil then
		return false
	end
	Mouse.click(row)
	if index == nil then
		return false
	end
	return true
end

function Minimenu.clicked(): MenuClick?
	return menu_click()
end

local function is_new(now: MenuClick, before: MenuClick?): boolean
	if before == nil then
		return true
	end
	return now.age < before.age
		or now.x ~= before.x
		or now.y ~= before.y
		or now.entry.option ~= before.entry.option
		or now.entry.raw_target ~= before.entry.raw_target
end

Minimenu.CLICK_TIMEOUT = 600

function Minimenu.wait_click(before: MenuClick?, timeout_ms: number?): MenuClick?
	local timeout = timeout_ms or Minimenu.CLICK_TIMEOUT
	local waited = 0
	while true do
		local now = menu_click()
		if now == nil then
			return nil
		end
		if is_new(now, before) then
			return now
		end
		if waited >= timeout then
			return nil
		end
		sleep(25)
		waited += 25
	end
end

function Minimenu.is_open(): boolean
	return menu_open()
end

local function wait_open(want: boolean, timeout_ms: number): boolean
	local waited = 0
	while true do
		local open = menu_open()
		if open == nil then
			return false
		end
		if open == want then
			return true
		end
		if waited >= timeout_ms then
			return false
		end
		sleep(25)
		waited += 25
	end
end

function Minimenu.wait_open(timeout_ms: number?): boolean
	return wait_open(true, timeout_ms or 600)
end

function Minimenu.open(timeout_ms: number?): boolean
	local open = menu_open()
	if open == nil then
		return false
	end
	if open then
		return true
	end
	Mouse.click(nil, "right")
	return wait_open(true, timeout_ms or 600)
end

function Minimenu.bounds(margin: number?, level: number?): (Geometry.Box?, Host.Connection?)
	local menu, scale = level_layout(level)
	local conn = connection()
	if menu == nil or scale == nil then
		return nil, nil
	end
	local grow = (margin or 0) * scale
	return Geometry.Box.new(
		menu.x * scale - grow,
		menu.y * scale - grow,
		(menu.x + menu.width) * scale + grow,
		(menu.y + menu.height) * scale + grow
	),
		conn
end

local function grown(level: Level, grow: number, scale: number)
	return Geometry.Box.new(
		(level.x - grow) * scale,
		(level.y - grow) * scale,
		(level.x + level.width + grow) * scale,
		(level.y + level.height + grow) * scale
	)
end

function Minimenu.hover_bounds(level: number?): Geometry.Box?
	local menu, scale = level_layout(level)
	if menu == nil or scale == nil then
		return nil
	end
	return grown(menu, menu.margin + 0.5, scale)
end

function Minimenu.overlaps(area: Geometry.Box): boolean
	if not menu_open() then
		return false
	end
	local level = 0
	while true do
		local box = Minimenu.hover_bounds(level)
		if box == nil then
			return false
		end
		if area.x1 <= box.x2 and area.x2 >= box.x1 and area.y1 <= box.y2 and area.y2 >= box.y1 then
			return true
		end
		level += 1
	end
end

Minimenu.CLOSE_ATTEMPTS = 3

local function move_away(menu: Host.MenuLayout, scale: number): boolean
	local conn = connection()
	local keep_out: { Geometry.Box } = {}
	for _, level in { menu :: any, table.unpack(menu.submenus :: { any }) } do
		table.insert(keep_out, grown(level, Minimenu.MARGIN, scale))
	end
	local function near(p: Geometry.Point): boolean
		for _, box in keep_out do
			if Geometry.Box.contains(box, p) then
				return true
			end
		end
		return false
	end
	for _ = 1, 100 do
		local away = Geometry.Point.new(Random.int(10, conn.width - 10), Random.int(10, conn.height - 10))
		if not near(away) then
			Mouse.move(away)
			return true
		end
	end
	return false
end

function Minimenu.close(timeout_ms: number?): boolean
	for _ = 1, Minimenu.CLOSE_ATTEMPTS do
		local menu, scale = layout()
		if menu == nil or scale == nil then
			return menu_open() == false
		end
		if not move_away(menu, scale) then
			return false
		end
		if wait_open(false, timeout_ms or 600) then
			return true
		end
	end
	return false
end

Minimenu.SUBMENU_TIMEOUT = 600

function Minimenu.submenu(level: number?): Host.MenuSubmenu?
	local menu = layout()
	if menu == nil then
		return nil
	end
	return menu.submenus[level or #menu.submenus]
end

local function submenu_index(entries: { MenuEntry }, option: string?, target: Target?): number?
	for i, entry in entries do
		if entry.submenu and (option == nil or Minimenu.matches(entry, option, target)) then
			return i
		end
	end
	return nil
end

function Minimenu.has_submenu(option: string?, target: Target?): boolean
	if not menu_open() then
		return false
	end
	local entries = menu()
	if entries == nil then
		return false
	end
	return submenu_index(entries, option, target) ~= nil
end

function Minimenu.is_submenu_open(level: number?): boolean
	if not menu_open() then
		return false
	end
	local menu = layout()
	if menu == nil then
		return false
	end
	return #menu.submenus >= (level or 1)
end

local function move_steady(target: Geometry.Box)
	local miss = Mouse.miss_chance
	Mouse.miss_chance = 0
	local ok, err = pcall(Mouse.move, target, true, nil)
	Mouse.miss_chance = miss
	if not ok then
		error(err, 0)
	end
end

local function wait_submenu(level: number, index: number, timeout_ms: number): boolean
	local waited = 0
	while true do
		local menu = layout()
		if menu == nil then
			return false
		end
		local sub = menu.submenus[level + 1]
		if sub and sub.row == index then
			return true
		end
		if waited >= timeout_ms then
			Log.log("Minimenu", "the submenu didn't open")
			return false
		end
		sleep(25)
		waited += 25
	end
end

function Minimenu.open_submenu(option: string?, target: Target?, timeout_ms: number?): boolean
	if not Minimenu.open() then
		Log.log("Minimenu", "the menu didn't open")
		return false
	end
	local entries = menu()
	if entries == nil then
		return false
	end
	local index = submenu_index(entries, option, target)
	if index == nil then
		return false
	end
	local menu = layout()
	if menu == nil then
		return false
	end
	if menu.submenus[1] and menu.submenus[1].row == index then
		return true
	end
	local row = Minimenu.row(index)
	if row == nil then
		return false
	end
	move_steady(row)
	return wait_submenu(0, index, timeout_ms or Minimenu.SUBMENU_TIMEOUT)
end

function Minimenu.submenu_entries(option: string?, target: Target?): { MenuEntry }?
	local open = Minimenu.is_submenu_open()
	if not open then
		local opened = Minimenu.open_submenu(option, target)
		if not opened then
			return nil
		end
	end
	local sub = Minimenu.submenu()
	if sub == nil then
		return nil
	end
	return sub.entries
end

local function find_in(sub: Host.MenuSubmenu, option: string, target: Target?): (number?, { MenuEntry }?)
	for i, entry in sub.entries do
		if Minimenu.matches(entry, option, target) then
			return i, sub.entries
		end
	end
	return nil, sub.entries
end

function Minimenu.find_submenu(option: string, target: Target?): (number?, { MenuEntry }?)
	local sub = Minimenu.submenu()
	if sub == nil then
		return nil, nil
	end
	return find_in(sub, option, target)
end

function Minimenu.hover_submenu(option: string, target: Target?): boolean
	local menu, scale = layout()
	if menu == nil or scale == nil then
		return false
	end
	local level = #menu.submenus
	local sub = menu.submenus[level]
	if sub == nil then
		return false
	end
	local index = find_in(sub, option, target)
	if index == nil then
		return false
	end
	local mouse = Mouse.position()
	local inside = Geometry.Box.new(
		(sub.x + 4) * scale,
		(sub.y + 4) * scale,
		(sub.x + sub.width - 4) * scale,
		(sub.y + sub.height - 4) * scale
	)
	if mouse and not Geometry.Box.contains(inside, mouse) then
		local parent: Level = if level == 1 then menu :: any else menu.submenus[level - 1] :: any
		local left = sub.x < parent.x
		local x = if left then sub.x + sub.width - 12 else sub.x + 12
		local y = math.clamp(mouse.y / scale, sub.y + 6, sub.y + sub.height - 6)
		move_steady(Geometry.Box.new((x - 4) * scale, (y - 2) * scale, (x + 4) * scale, (y + 2) * scale))
	end
	local row = row_of(sub :: any, scale, index)
	if row == nil then
		return false
	end
	move_steady(row)
	return true
end

local function on_submenu_row(option: string, target: Target?): boolean
	local menu, scale = layout()
	local sub = if menu then menu.submenus[#menu.submenus] else nil
	local index = if sub then find_in(sub, option, target) else nil
	local mouse = Mouse.position()
	if sub == nil or scale == nil or index == nil or mouse == nil then
		return false
	end
	local row = row_of(sub :: any, scale, index)
	return row ~= nil and mouse.y >= row.y1 and mouse.y <= row.y2
end

function Minimenu.select_submenu(option: string, target: Target?, parent: string?): boolean
	if not Minimenu.open_submenu(parent) then
		return false
	end
	if not Minimenu.hover_submenu(option, target) then
		return false
	end
	if not on_submenu_row(option, target) then
		if not Minimenu.hover_submenu(option, target) or not on_submenu_row(option, target) then
			Log.log("Minimenu", `couldn't keep the mouse on "{option}" in the submenu`)
			return false
		end
	end
	Mouse.click()
	return true
end

Minimenu.EDIT_TIMEOUT = 600
Minimenu.SAVE_TIMEOUT = 2000
Minimenu.SHIFT_MS = { 60, 140 }
Minimenu.CONTROL_MS = { 70, 150 }

local function control(rect: Host.MenuRect, scale: number): Geometry.Box
	local inset = rect.width / 4
	return Geometry.Box.new(
		(rect.x + inset) * scale,
		(rect.y + inset) * scale,
		(rect.x + rect.width - inset) * scale,
		(rect.y + rect.height - inset) * scale
	)
end

local function click_menu(box: Geometry.Box): boolean
	move_steady(box)
	Random.sleep(Minimenu.CONTROL_MS[1], Minimenu.CONTROL_MS[2])
	if not Minimenu.is_open() then
		return false
	end
	Mouse.click()
	return true
end

local function wait_layout(check: (Host.MenuLayout) -> boolean, timeout_ms: number): boolean
	local deadline = time() + timeout_ms
	while true do
		local menu = Host.menu_layout()
		if menu == nil then
			return false
		end
		if check(menu) then
			return true
		end
		if time() >= deadline then
			return false
		end
		sleep(25)
	end
end

function Minimenu.is_editing(): boolean
	local menu = Host.menu_layout()
	return menu ~= nil and menu.editing
end

function Minimenu.open_editor(timeout_ms: number?): boolean
	local menu, scale = layout()
	if menu == nil or scale == nil then
		return false
	end
	if menu.editing then
		return true
	end
	if menu.edit_button == nil or not click_menu(control(menu.edit_button, scale)) then
		return false
	end
	return wait_layout(function(now)
		return now.editing
	end, timeout_ms or Minimenu.EDIT_TIMEOUT)
end

local RESET_KIND = -3
local WALK_HERE = "walk here"

local function edit_subject(target: string, alt: boolean): boolean
	if Minimenu.is_open() then
		return false
	end
	if alt then
		Keyboard.key_down(Keyboard.keys.LSHIFT)
	end
	local ok, opened = pcall(function()
		if alt then
			Random.sleep(Minimenu.SHIFT_MS[1], Minimenu.SHIFT_MS[2])
		end
		return Minimenu.open()
	end)
	if alt then
		Keyboard.key_up(Keyboard.keys.LSHIFT)
	end
	if not ok then
		error(opened, 0)
	end
	local opened_layout = Host.menu_layout()
	if not opened or opened_layout == nil then
		return false
	end
	if opened_layout.alt == nil then
		Log.log("Minimenu", "the agent can't tell whether the menu opened with Shift held")
		return false
	end
	if opened_layout.alt ~= alt then
		Log.log("Minimenu", "the menu didn't open with the swaps asked for")
		return false
	end
	if not Minimenu.open_editor() then
		Log.log("Minimenu", "edit mode didn't open")
		return false
	end
	local name = string.lower(subject_name(target))
	for i, entry in menu() or {} do
		if entry.submenu and string.lower(subject_name(entry.target)) == name then
			local row = Minimenu.row(i)
			if row == nil then
				return false
			end
			move_steady(row)
			return wait_submenu(0, i, Minimenu.SUBMENU_TIMEOUT)
		end
	end
	Log.log("Minimenu", `edit mode has no "{target}"`)
	return false
end

local function wait_saved(target: string, alt: boolean, saved: (Host.EntrySwap?) -> boolean): boolean
	local deadline = time() + Minimenu.SAVE_TIMEOUT
	while true do
		if saved(Minimenu.swap_for(target, nil, alt)) then
			return true
		end
		if time() >= deadline then
			return false
		end
		sleep(100)
	end
end

local function first(swap: Host.EntrySwap?): string?
	if swap == nil then
		return nil
	end
	local below = false
	for _, option in swap.options do
		if not option.hidden then
			if not option.below_walk then
				return string.lower(option.option)
			end
			below = true
		end
	end
	return if below then WALK_HERE else nil
end

local function editing(action: () -> boolean): boolean
	local ok, done = pcall(action)
	local closed = Minimenu.close()
	if not ok then
		error(done, 0)
	end
	if not closed then
		Log.log("Minimenu", "the menu didn't close, so the client hasn't saved the swaps")
		return false
	end
	return done
end

function Minimenu.set_left_click(option: string, target: string, alt: boolean?): boolean
	local shift = alt == true
	local wanted = string.lower(option)
	local before = Minimenu.swap_for(target, nil, shift)
	if first(before) == wanted then
		return true
	end
	local moved = false
	local done = editing(function(): boolean
		if not edit_subject(target, shift) then
			return false
		end
		if not Minimenu.hover_submenu(option) then
			Log.log("Minimenu", `"{target}" has no "{option}" to swap`)
			return false
		end
		local menu, scale = layout()
		local sub = menu and menu.submenus[1]
		if sub == nil or scale == nil then
			return false
		end
		local index = find_in(sub, option)
		if index == 1 then
			return true
		end
		local box = index and sub.controls[index] and sub.controls[index].move_first
		if box == nil or not click_menu(control(box, scale)) then
			return false
		end
		moved = true
		return wait_layout(function(now)
			local entry = now.submenus[1] and now.submenus[1].entries[1]
			return entry ~= nil and string.lower(entry.option) == wanted
		end, Minimenu.EDIT_TIMEOUT)
	end)
	if not done then
		return false
	end
	if not moved then
		return true
	end
	return wait_saved(target, shift, function(swap)
		return first(swap) == wanted or (before ~= nil and swap == nil)
	end)
end

function Minimenu.reset_swap(target: string, alt: boolean?): boolean
	local shift = alt == true
	if Minimenu.swap_for(target, nil, shift) == nil then
		return true
	end
	local done = editing(function(): boolean
		if not edit_subject(target, shift) then
			return false
		end
		local sub = Minimenu.submenu(1)
		if sub == nil then
			return false
		end
		local last = #sub.entries
		local controls = sub.controls[last]
		if controls == nil or controls.edit_kind ~= RESET_KIND then
			return false
		end
		if not Minimenu.hover_submenu(sub.entries[last].option) then
			return false
		end
		Random.sleep(Minimenu.CONTROL_MS[1], Minimenu.CONTROL_MS[2])
		if not Minimenu.is_open() then
			return false
		end
		Mouse.click()
		local deadline = time() + Minimenu.EDIT_TIMEOUT
		while Minimenu.swap_for(target, nil, shift) ~= nil do
			if time() >= deadline then
				return false
			end
			sleep(50)
		end
		return true
	end)
	return done and wait_saved(target, shift, function(swap)
		return swap == nil
	end)
end

return Minimenu
