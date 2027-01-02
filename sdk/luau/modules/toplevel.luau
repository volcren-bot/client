--!strict
local Host = require("@volcren/host")
local sleep = Host.sleep
type Widget = Host.Widget
local Biometrics = require("@volcren/biometrics")
local GameVal = require("@volcren/game_val")
local Geometry = require("@volcren/geometry")
local Keyboard = require("@volcren/keyboard")
local Log = require("@volcren/log")
local Mouse = require("@volcren/mouse")
local Random = require("@volcren/random")
local Widgets = require("@volcren/widgets")
local Box = Geometry.Box
type Box = Geometry.Box
type Point = Geometry.Point

export type Slot = "modal" | "crm" | "floater"

export type Open = {
	group: number,
	slot: Slot,
}

local Toplevel = {}

Toplevel.SLOTS = {
	[161] = { modal = 16, crm = 17, floater = 18 },
	[164] = { modal = 16, crm = 17, floater = 18 },
	[165] = { modal = 14, crm = 15, floater = 41 },
	[548] = { modal = 41, crm = 42, floater = 43 },
}

Toplevel.LAYOUT = {
	[161] = { viewport = 91, blockers = { 95, 96, 97 } },
	[164] = { viewport = 88, blockers = { 92, 93, 94, 95, 96 } },
	[548] = { viewport = 26, blockers = {} },
}

local ORDER: { Slot } = { "modal", "floater", "crm" }

local function shows_anything(group: number): boolean
	local child = 0
	local w = Host.widget(group, child)
	while w ~= nil do
		if not w.hidden then
			if w.kind ~= Widgets.LAYER then
				return true
			end
			for _, inner in Host.widget_children(group, child) or {} do
				if not inner.hidden then
					return true
				end
			end
		end
		child += 1
		w = Host.widget(group, child)
	end
	return false
end

local function interfaces_of(root: number?): { Open }?
	if root == nil then
		return {}
	end
	local slots = Toplevel.SLOTS[root]
	if slots == nil then
		return nil
	end
	local open = Host.sub_interfaces()
	if open == nil then
		return nil
	end
	local found: { Open } = {}
	for _, slot: Slot in ORDER do
		for _, s in open do
			local in_slot = s.parent_group == root and s.parent_child == slots[slot]
			if in_slot and (slot ~= "crm" or shows_anything(s.group)) then
				table.insert(found, { group = s.group, slot = slot })
			end
		end
	end
	return found
end

local function root(): number?
	return Host.game_state().root_interface
end

function Toplevel.interfaces(): { Open }?
	return interfaces_of(root())
end

function Toplevel.interface(): number?
	local open = Toplevel.interfaces()
	if open == nil then
		return nil
	end
	return if open[1] then open[1].group else nil
end

function Toplevel.interface_name(): string?
	local group = Toplevel.interface()
	if group == nil then
		return nil
	end
	return GameVal.interface(group)
end

function Toplevel.has_interface(): boolean
	local open = Toplevel.interfaces()
	if open == nil then
		return false
	end
	return #open > 0
end

local ESC_TO_CLOSE_VARBIT = 4681
local CLOSE_POLL_MS = 100
local CLOSE_TIMEOUT_MS = 1800
local CLOSE_CLEAR_MS = 600
local REOPEN_GAP_MS = { 620, 800 }
local last_closed_at = -math.huge

local function wait_for(closed: () -> boolean, timeout_ms: number): boolean
	local waited = 0
	while waited < timeout_ms do
		sleep(CLOSE_POLL_MS)
		waited += CLOSE_POLL_MS
		if closed() then
			last_closed_at = Host.time()
			return true
		end
	end
	return false
end

function Toplevel.wait_reopen()
	local gap = Random.range(REOPEN_GAP_MS[1], REOPEN_GAP_MS[2])
	local left = last_closed_at + gap - Host.time()
	if left > 0 then
		sleep(left)
	end
end

Toplevel.ESCAPE_TRIES = 3
Toplevel.ESCAPE_PAUSE_MS = { 150, 400 }
local escape_disabled = false

function Toplevel.escape_enabled(): boolean
	return not escape_disabled
end

function Toplevel.reset_escape()
	escape_disabled = false
end

local function escape_close(closed: () -> boolean, timeout_ms: number, name: () -> string): boolean
	if escape_disabled then
		return false
	end
	for attempt = 1, Toplevel.ESCAPE_TRIES do
		Keyboard.key_press(Keyboard.keys.ESCAPE)
		if wait_for(closed, timeout_ms) then
			return true
		end
		if attempt < Toplevel.ESCAPE_TRIES then
			sleep(Random.range(Toplevel.ESCAPE_PAUSE_MS[1], Toplevel.ESCAPE_PAUSE_MS[2]))
		end
	end
	escape_disabled = true
	Log.warn(
		"Toplevel",
		`Escape to close has been disabled because it failed {Toplevel.ESCAPE_TRIES} times closing interface {name()}, only the mouse will close interfaces from now on`
	)
	return false
end

local CLOSE_ACTIONS = { Close = true, Exit = true }
local MAX_STATIC_CHILDREN = 512

local function is_close_button(w: Widget): boolean
	return not w.hidden and w.action ~= nil and CLOSE_ACTIONS[w.action] == true and w.width > 0 and w.height > 0
end

local function close_button_of(group: number): Widget?
	for child = 0, MAX_STATIC_CHILDREN - 1 do
		local w = Host.widget(group, child)
		if w == nil then
			return nil
		end
		if is_close_button(w) then
			return w
		end
		for _, k in ipairs(Host.widget_children(group, child) or {}) do
			if is_close_button(k) then
				return k
			end
		end
	end
	return nil
end

local function mouse_clear(timeout_ms: number?): boolean
	for _ = 1, #ORDER do
		local group = Toplevel.interface()
		if group == nil then
			return true
		end
		local function button(): Widget?
			return close_button_of(group)
		end
		if not Toplevel.close(group, button, 0, timeout_ms) then
			return false
		end
	end
	return not Toplevel.has_interface()
end

function Toplevel.escape_clear(timeout_ms: number?): boolean
	if not Toplevel.has_interface() then
		return true
	end
	if
		Host.varbit(ESC_TO_CLOSE_VARBIT) ~= 0
		and escape_close(
			function()
				return not Toplevel.has_interface()
			end,
			timeout_ms or CLOSE_CLEAR_MS,
			function()
				return Toplevel.interface_name() or tostring(Toplevel.interface())
			end
		)
	then
		return true
	end
	return mouse_clear(timeout_ms)
end

function Toplevel.escape_chance(key_probability: number?): number?
	return if key_probability ~= nil and key_probability > 0 then key_probability else nil
end

function Toplevel.close(
	group: number | string,
	button: () -> Widget?,
	key_probability: number?,
	timeout_ms: number?
): boolean
	if not Toplevel.is_open(group) then
		return true
	end
	local timeout = timeout_ms or CLOSE_TIMEOUT_MS
	local probability = key_probability or Biometrics.get_probability(Biometrics.ESCAPE)
	local function closed(): boolean
		return not Toplevel.is_open(group)
	end
	if Host.varbit(ESC_TO_CLOSE_VARBIT) ~= 0 and not escape_disabled and Random.chance(probability) then
		local function name(): string
			if type(group) == "string" then
				return group
			end
			return GameVal.interface(group) or tostring(group)
		end
		if escape_close(closed, timeout, name) then
			return true
		end
	end

	for _ = 1, 3 do
		local close = button()
		if close == nil then
			Log.log("Toplevel", "the close button isn't available")
			return false
		end
		Mouse.click(close)
		if wait_for(closed, timeout) then
			return true
		end
	end
	Log.log("Toplevel", "the interface didn't close")
	return false
end

function Toplevel.is_open(interface: number | string): boolean
	local open = Toplevel.interfaces()
	if open == nil then
		return false
	end
	local wanted = if type(interface) == "string" then string.lower(interface) else nil
	for _, o in ipairs(open) do
		if o.group == interface then
			return true
		end
		if wanted then
			local name = GameVal.interface(o.group)
			if name and string.lower(name) == wanted then
				return true
			end
		end
	end
	return false
end

local function box_of(group: number, child: number): Box?
	local w = Host.widget(group, child)
	return if w then Box.from_area(w) else nil
end

function Toplevel.viewport(): Box?
	local top = root()
	if top == nil then
		return nil
	end
	local layout = Toplevel.LAYOUT[top]
	if layout == nil then
		return nil
	end
	return box_of(top, layout.viewport)
end

local function panel_blockers_of(top: number?): { Box }?
	if top == nil then
		return nil
	end
	local layout = Toplevel.LAYOUT[top]
	if layout == nil then
		return nil
	end
	local boxes: { Box } = {}
	for _, child in ipairs(layout.blockers) do
		local b = box_of(top, child)
		if b then
			table.insert(boxes, b)
		end
	end
	return boxes
end

function Toplevel.panel_blockers(): { Box }?
	return panel_blockers_of(root())
end

function Toplevel.blockers(): { Box }?
	local top = root()
	local boxes = panel_blockers_of(top)
	if boxes == nil then
		return nil
	end
	local open = interfaces_of(top)
	for _, o in ipairs(open or {}) do
		local b = box_of(o.group, 0)
		if b then
			table.insert(boxes, b)
		end
	end
	return boxes
end

function Toplevel.is_visible(p: Point, viewport: Box?, blockers: { Box }?): boolean
	local view = viewport or Toplevel.viewport()
	if view == nil or not Box.contains(view, p) then
		return false
	end
	for _, b in ipairs(blockers or Toplevel.blockers() or {}) do
		if Box.contains(b, p) then
			return false
		end
	end
	return true
end

function Toplevel.visible_point(area: Box): Point?
	local view = Toplevel.viewport()
	if view == nil then
		return nil
	end
	local blockers = Toplevel.blockers() or {}
	local center = Box.center(area)
	local best: Point? = nil
	local best_distance = math.huge
	local steps = 6
	for i = 0, steps do
		for j = 0, steps do
			local p = Geometry.Point.new(
				math.round(area.x1 + (area.x2 - area.x1) * i / steps),
				math.round(area.y1 + (area.y2 - area.y1) * j / steps)
			)
			if Toplevel.is_visible(p, view, blockers) then
				local d = Geometry.Point.distance(p, center)
				if d < best_distance then
					best, best_distance = p, d
				end
			end
		end
	end
	return best
end

return Toplevel
