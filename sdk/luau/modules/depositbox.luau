--!strict
local Host = require("@volcren/host")
local widget_children = Host.widget_children
type Widget = Host.Widget
type MenuEntry = Host.MenuEntry
type Loc = Host.Loc
local Geometry = require("@volcren/geometry")
type Box = Geometry.Box
local Item = require("@volcren/item")
local Mouse = require("@volcren/mouse")
type Item = Item.Item
local Bankmain = require("@volcren/bankmain")
local Chat = require("@volcren/chat")
local Clickbox = require("@volcren/clickbox")
local Interact = require("@volcren/interact")
local Inv = require("@volcren/inv")
local Inventory = require("@volcren/inventory")
local Log = require("@volcren/log")
local Minimenu = require("@volcren/minimenu")
local Objects = require("@volcren/objects")
local Toplevel = require("@volcren/toplevel")
local Walker = require("@volcren/walker")
local Widgets = require("@volcren/widgets")

local GROUP = 192
local INVENTORY_CONTAINER = 93
local INVENTORY_SIZE = 28
local EQUIPMENT_CONTAINER = 94
local EQUIPMENT_SIZE = 14

local SLOTS_CHILD = 24
local PANEL_CHILD = 1
local MENU_BUTTON_CHILD = 2
local MENU_CHILD = 41
local WORN_BUTTON_CHILD = 42
local WORN_BUTTON_HIDDEN_VARBIT = 20095
local LOCKS_CHILD = 34
local LOCK_SETTINGS_OPTION = "Deposit Lock Settings"
local ENABLE_LOCKS_OPTION = "Enable inventory locks"
local DISABLE_LOCKS_OPTION = "Disable inventory locks"
local LOCK_SETTINGS_GROUP = 906
local LOCK_SETTINGS_ENABLE_CHILD = 10
local LOCK_SETTINGS_OPTIONS_CHILD = 11
local LOCK_SETTINGS_DONE_CHILD = 12
local TITLE_INDEX = 1
local CLOSE_INDEX = 11

local EQUIPMENT_CHILDREN: { [number]: number } = {
	[0] = 10,
	[1] = 11,
	[2] = 12,
	[3] = 13,
	[4] = 14,
	[5] = 15,
	[7] = 16,
	[9] = 17,
	[10] = 18,
	[12] = 19,
	[13] = 20,
}

export type DepositButton = "WORN" | "INVENTORY" | "LOOT"
export type Quantity = Bankmain.Quantity

local DEPOSIT_BUTTONS: { [DepositButton]: number } = { WORN = 30, INVENTORY = 31, LOOT = 32 }

local QUANTITY_BUTTONS: { [Quantity]: number } = { ONE = 35, FIVE = 36, TEN = 37, CUSTOM = 38, ALL = 39 }
local LIT_SPRITE_FIRST = 1150
local LIT_SPRITE_LAST = 1158

local OBJECT_NAME = "Bank deposit box"
local OPEN_TIMEOUT_MS = 3000
local POLL_MS = 50
local SELECT_TIMEOUT_MS = 1800
local CLOSE_TIMEOUT_MS = 600
local ENTER_AMOUNT_TIMEOUT_MS = 2500
local DEPOSITED_TIMEOUT_MS = 1800
local STEPS: { { amount: number, quantity: Quantity } } = {
	{ amount = 10, quantity = "TEN" },
	{ amount = 5, quantity = "FIVE" },
	{ amount = 1, quantity = "ONE" },
}

export type Deposit = {
	item: Item,
	quantity: number?,
}
export type Entry = Item | Deposit

local function child(child_id: number, index: number): Widget?
	local kids = widget_children(GROUP, child_id)
	if kids == nil then
		return nil
	end
	for _, k in ipairs(kids) do
		if k.index == index then
			return k
		end
	end
	return nil
end

local function component(child_id: number): Widget?
	return Host.widget(GROUP, child_id)
end

local function title(): string?
	local w = child(PANEL_CHILD, TITLE_INDEX)
	if w == nil then
		return nil
	end
	return w.text or ""
end

local function is_open(): boolean
	if not Toplevel.is_open(GROUP) then
		return false
	end
	local text = title()
	if text == nil then
		return false
	end
	return string.find(string.lower(text), "deposit", 1, true) ~= nil
end

local function slot_boxes(): { [number]: Widget }?
	local kids = widget_children(GROUP, SLOTS_CHILD)
	if kids == nil then
		return nil
	end
	local by_slot: { [number]: Widget } = {}
	for _, w in ipairs(kids) do
		by_slot[w.index] = w
	end
	if next(by_slot) == nil then
		return nil
	end
	return by_slot
end

local function equipment_boxes(): { [number]: Widget }?
	local by_slot: { [number]: Widget } = {}
	for slot, child_id in pairs(EQUIPMENT_CHILDREN) do
		local w = component(child_id)
		if w == nil then
			return nil
		end
		by_slot[slot] = w
	end
	return by_slot
end

local function inventory_owns(slot: number): (MenuEntry) -> boolean
	return function(entry: MenuEntry): boolean
		return entry.id == GROUP * 65536 + SLOTS_CHILD and entry.index == slot
	end
end

local function equipment_owns(slot: number): (MenuEntry) -> boolean
	local child_id = EQUIPMENT_CHILDREN[slot]
	return function(entry: MenuEntry): boolean
		return child_id ~= nil and entry.id == GROUP * 65536 + child_id
	end
end

local items = Inv.new(INVENTORY_CONTAINER, INVENTORY_SIZE, {
	open = is_open,
	boxes = slot_boxes,
	owns = inventory_owns,
})

local equipment = Inv.new(EQUIPMENT_CONTAINER, EQUIPMENT_SIZE, {
	open = is_open,
	boxes = equipment_boxes,
	owns = equipment_owns,
})

local DepositBox = {}

DepositBox.GROUP = GROUP
DepositBox.LOCK_SETTINGS_GROUP = LOCK_SETTINGS_GROUP
DepositBox.OBJECT_NAME = OBJECT_NAME
DepositBox.DEPOSIT_BUTTONS = DEPOSIT_BUTTONS
DepositBox.QUANTITY_BUTTONS = QUANTITY_BUTTONS
DepositBox.QUANTITY_ALL = 0
DepositBox.QUANTITY_ALL_BUT_ONE = -1
DepositBox.EMPTY = "Empty"
DepositBox.CONTAINERS = {
	"Log basket",
	"Open log basket",
	"Seed box",
	"Open seed box",
	"Gem bag",
	"Open gem bag",
	"Plank sack",
	"Herb sack",
	"Open herb sack",
	"Coal bag",
	"Open coal bag",
	"Fish barrel",
	"Open fish barrel",
	"Fish sack barrel",
	"Open fish sack barrel",
} :: { Item }
DepositBox.items = items
DepositBox.equipment = equipment

DepositBox.quantity_of = Bankmain.quantity_of

DepositBox.title = title

DepositBox.is_open = is_open

function DepositBox.wait_open(timeout_ms: number?): boolean
	return Widgets.wait_until(is_open, timeout_ms or OPEN_TIMEOUT_MS, POLL_MS)
end

function DepositBox.bounds(): Box?
	local w = component(PANEL_CHILD)
	if w == nil then
		return nil
	end
	return Geometry.Box.from_area(w)
end

function DepositBox.slots_area(): Box?
	local w = component(SLOTS_CHILD)
	if w == nil then
		return nil
	end
	return Geometry.Box.from_area(w)
end

function DepositBox.find_item_boundaries(): { Box }?
	local used = items.used()
	if used == nil then
		return nil
	end
	local all = items.boxes()
	if all == nil then
		return nil
	end
	local boxes: { Box } = {}
	for _, slot in ipairs(used) do
		local w = all[slot]
		if w then
			table.insert(boxes, Geometry.Box.from_area(w))
		end
	end
	return boxes
end

function DepositBox.quantity_selected(quantity: Quantity): boolean
	local kids = widget_children(GROUP, QUANTITY_BUTTONS[quantity])
	if kids == nil then
		return false
	end
	for _, k in ipairs(kids) do
		if k.sprite >= LIT_SPRITE_FIRST and k.sprite <= LIT_SPRITE_LAST then
			return true
		end
	end
	return false
end

function DepositBox.select_quantity(quantity: Quantity): boolean
	if DepositBox.quantity_selected(quantity) then
		return true
	end
	local w = component(QUANTITY_BUTTONS[quantity])
	if w == nil then
		return false
	end
	Mouse.click(w)
	return Widgets.wait_until(function()
		return DepositBox.quantity_selected(quantity)
	end, SELECT_TIMEOUT_MS, POLL_MS)
end

function DepositBox.select_quantity_async(quantity: Quantity, force: boolean?): boolean
	if not force and DepositBox.quantity_selected(quantity) then
		return true
	end
	local w = component(QUANTITY_BUTTONS[quantity])
	if w == nil then
		return false
	end
	return Mouse.click_async(w)
end

function DepositBox.click_button(button: DepositButton): boolean
	if not is_open() then
		return false
	end
	local w = component(DEPOSIT_BUTTONS[button])
	if w == nil or w.hidden then
		return false
	end
	Mouse.click(w)
	return true
end

local function shown(group: number, child_id: number): Widget?
	local w = Host.widget(group, child_id)
	if w == nil or w.hidden then
		return nil
	end
	return w
end

local function click_until(group: number, child_id: number, check: () -> boolean, timeout_ms: number?): boolean
	if check() then
		return true
	end
	local w = shown(group, child_id)
	if w == nil then
		return false
	end
	Mouse.click(w)
	return Widgets.wait_for(check, timeout_ms or SELECT_TIMEOUT_MS, POLL_MS)
end

function DepositBox.menu_is_open(): boolean
	return is_open() and shown(GROUP, MENU_CHILD) ~= nil
end

function DepositBox.set_menu_open(open: boolean, timeout_ms: number?): boolean
	if not is_open() then
		return false
	end
	return click_until(GROUP, MENU_BUTTON_CHILD, function()
		return DepositBox.menu_is_open() == open
	end, timeout_ms)
end

function DepositBox.worn_button_shown(): boolean?
	local v = Host.varbit(WORN_BUTTON_HIDDEN_VARBIT)
	if v == nil then
		return nil
	end
	return v == 0
end

function DepositBox.set_worn_button(visible: boolean, timeout_ms: number?): boolean
	if DepositBox.worn_button_shown() == visible then
		return true
	end
	local was_open = DepositBox.menu_is_open()
	if not DepositBox.set_menu_open(true, timeout_ms) then
		return false
	end
	local set = click_until(GROUP, WORN_BUTTON_CHILD, function()
		return DepositBox.worn_button_shown() == visible
	end, timeout_ms)
	return (was_open or DepositBox.set_menu_open(false, timeout_ms)) and set
end

function DepositBox.lock_settings_is_open(): boolean
	return shown(LOCK_SETTINGS_GROUP, LOCK_SETTINGS_DONE_CHILD) ~= nil
end

function DepositBox.open_lock_settings(timeout_ms: number?): boolean
	if DepositBox.lock_settings_is_open() then
		return true
	end
	local w = if is_open() then shown(GROUP, LOCKS_CHILD) else nil
	if w == nil or not Interact.with(w, LOCK_SETTINGS_OPTION) then
		return false
	end
	return Widgets.wait_for(DepositBox.lock_settings_is_open, timeout_ms or SELECT_TIMEOUT_MS, POLL_MS)
end

function DepositBox.close_lock_settings(timeout_ms: number?): boolean
	return click_until(LOCK_SETTINGS_GROUP, LOCK_SETTINGS_DONE_CHILD, function()
		return not DepositBox.lock_settings_is_open()
	end, timeout_ms)
end

function DepositBox.set_locks_ignored(ignored: boolean, timeout_ms: number?): boolean
	local function set(): boolean
		return Inventory.locks_ignored() == ignored
	end
	if set() then
		return true
	end
	if DepositBox.lock_settings_is_open() then
		return click_until(LOCK_SETTINGS_GROUP, LOCK_SETTINGS_ENABLE_CHILD, set, timeout_ms)
	end
	local w = if is_open() then shown(GROUP, LOCKS_CHILD) else nil
	if w == nil or not Interact.with(w, if ignored then DISABLE_LOCKS_OPTION else ENABLE_LOCKS_OPTION) then
		return false
	end
	return Widgets.wait_for(set, timeout_ms or SELECT_TIMEOUT_MS, POLL_MS)
end

function DepositBox.set_lock_options(visible: boolean, timeout_ms: number?): boolean
	if Inventory.lock_options_shown() == visible then
		return true
	end
	local was_open = DepositBox.lock_settings_is_open()
	if not DepositBox.open_lock_settings(timeout_ms) then
		return false
	end
	local set = click_until(LOCK_SETTINGS_GROUP, LOCK_SETTINGS_OPTIONS_CHILD, function()
		return Inventory.lock_options_shown() == visible
	end, timeout_ms)
	return (was_open or DepositBox.close_lock_settings(timeout_ms)) and set
end

function DepositBox.enable_slot_locks(): boolean
	return DepositBox.set_locks_ignored(false) and DepositBox.set_lock_options(true)
end

function DepositBox.lock_slot(slot: number, locked: boolean): boolean
	local slots = Inventory.locked_slots()
	if slots == nil then
		return false
	end
	if (slots[slot] == true) == locked then
		return true
	end
	if not items.interact_slot(slot, if locked then "Lock-slot" else "Unlock-slot") then
		return false
	end
	return Inventory.wait_slot_locked(slot, locked)
end

function DepositBox.deposit_inventory(): boolean
	return DepositBox.click_button("INVENTORY")
end

function DepositBox.deposit_loot_bag(): boolean
	return DepositBox.click_button("LOOT")
end

function DepositBox.deposit_equipment(): boolean
	return DepositBox.click_button("WORN")
end

function DepositBox.close(key_probability: number?, timeout_ms: number?): boolean
	return Toplevel.close(GROUP, function()
		return child(PANEL_CHILD, CLOSE_INDEX)
	end, key_probability, timeout_ms)
end

local function option_for(amount: number): string
	if amount <= 0 then
		return "Deposit-All"
	end
	return `Deposit-{amount}`
end

local function deposit_slot(slot: number, amount: number, use_quantity_buttons: boolean): boolean
	local quantity: Quantity = DepositBox.quantity_of(amount)
	if use_quantity_buttons then
		if not DepositBox.select_quantity(quantity) then
			Log.log("DepositBox", `couldn't select the {quantity} deposit quantity`)
			return false
		end
		if quantity ~= "CUSTOM" then
			return items.click_slot(slot)
		end
		if not items.hover_slot(slot) then
			return false
		end
		local entries = Minimenu.entries()
		if entries == nil then
			return false
		end
		local top = entries[1]
		if top and string.lower(top.option) == string.lower(option_for(amount)) then
			return items.click_slot(slot)
		end
	elseif quantity ~= "CUSTOM" then
		return items.interact_slot(slot, option_for(amount))
	end

	if not items.interact_slot(slot, "Deposit-X") then
		return false
	end
	return Chat.answer_query("Enter amount", tostring(amount), ENTER_AMOUNT_TIMEOUT_MS) or false
end

local function wait_deposited(item: Item, from: number, wanted: number): number
	local left = from
	Widgets.wait_until(function(): boolean
		left = items.count_ex(item) or 0
		return from - left >= wanted
	end, DEPOSITED_TIMEOUT_MS)
	return from - left
end

local function deposit_in_steps(item: Item, amount: number, use_quantity_buttons: boolean): boolean
	local remaining = amount
	for _, step in ipairs(STEPS) do
		while remaining >= step.amount do
			local slots = items.indices_of(item)
			if slots == nil or #slots == 0 then
				return false
			end
			local before = items.count_ex(item) or 0
			if not deposit_slot(slots[math.random(1, #slots)], step.amount, use_quantity_buttons) then
				return false
			end
			local done = wait_deposited(item, before, math.min(step.amount, before))
			if done <= 0 then
				return false
			end
			remaining -= done
		end
	end
	return true
end

function DepositBox.deposit(item: Item, quantity: number?, use_quantity_buttons: boolean?): boolean
	local slots = items.indices_of(item)
	if slots == nil or #slots == 0 then
		return false
	end
	local amount = quantity or DepositBox.QUANTITY_ALL
	local buttons = use_quantity_buttons ~= false
	local slot = slots[math.random(1, #slots)]
	if DepositBox.quantity_of(amount) ~= "CUSTOM" then
		return deposit_slot(slot, amount, buttons)
	end
	local before = items.count_ex(item) or 0
	local wanted = math.min(amount, before)
	if deposit_slot(slot, amount, buttons) then
		local done = wait_deposited(item, before, wanted)
		if done >= wanted then
			return true
		end
		wanted -= done
	end
	Log.log("DepositBox", `depositing {amount} didn't take, depositing the last {wanted} in steps of 10, 5 and 1`)
	return deposit_in_steps(item, wanted, buttons)
end

local function as_deposit(entry: Entry): Deposit
	if type(entry) == "table" then
		return entry
	end
	return { item = entry }
end

function DepositBox.deposit_array(entries: { Entry }, use_quantity_buttons: boolean?): boolean
	local all_ok = true
	for _, entry in ipairs(entries) do
		local deposit = as_deposit(entry)
		if not DepositBox.deposit(deposit.item, deposit.quantity, use_quantity_buttons) then
			all_ok = false
		end
	end
	return all_ok
end

function DepositBox.deposit_different(keep: Item | { Item }, use_quantity_buttons: boolean?): boolean
	local matcher = Item.matcher(keep)
	local all = items.items()
	if all == nil then
		return false
	end
	local done: { [number]: boolean } = {}
	for _, s in ipairs(all) do
		if not Item.matches(matcher, s.id, s.name) and not done[s.id] then
			done[s.id] = true
			if not deposit_slot(s.slot, DepositBox.QUANTITY_ALL, use_quantity_buttons ~= false) then
				return false
			end
		end
	end
	return true
end

function DepositBox.empty(containers: { Item }?): boolean
	if not is_open() then
		return false
	end
	local emptied = true
	for _, slot in ipairs(items.indices_of(containers or DepositBox.CONTAINERS) or {}) do
		if not items.interact_slot(slot, DepositBox.EMPTY) then
			emptied = false
		end
	end
	return emptied
end

local function nearest_loc(loc: Loc?): Loc?
	if loc then
		return loc
	end
	local me = Walker.position()
	if me == nil then
		return nil
	end
	return Objects.nearest(OBJECT_NAME, me)
end

function DepositBox.hover(loc: Loc?, walk: boolean?): boolean
	local target = nearest_loc(loc)
	if target == nil then
		return false
	end
	if walk ~= false then
		local goal = { x = math.floor(target.x), y = math.floor(target.y) }
		local walked = Walker.walk(goal, { near = Clickbox.APPROACH_NEAR })
		if not walked then
			return walked
		end
	end
	return Objects.hover(target)
end

function DepositBox.open(loc: Loc?, walk: boolean?): boolean
	if is_open() then
		return true
	end
	if not Toplevel.escape_clear(CLOSE_TIMEOUT_MS) then
		return false
	end

	local target = nearest_loc(loc)
	if target == nil then
		return false
	end
	local picked
	if walk ~= false then
		picked = Objects.approach(target, "Deposit")
	else
		picked = Objects.interact(target, "Deposit")
	end
	if not picked then
		local uptext = Minimenu.uptext()
		if uptext == nil then
			return false
		end
		if not string.find(string.lower(uptext), "deposit box", 1, true) then
			return picked
		end
		local selected = Minimenu.select("Deposit", "deposit box")
		if not selected then
			return selected
		end
	end
	return DepositBox.wait_open(OPEN_TIMEOUT_MS)
end

return DepositBox
