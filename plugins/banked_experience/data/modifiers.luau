--!strict
local Types = require("../types")

local function set(names: string): { [string]: boolean }
	local found = {}
	for name in string.gmatch(names, "%S+") do
		found[name] = true
	end
	return found
end

local BONES = [[
	BONES WOLF_BONES BURNT_BONES MONKEY_BONES BAT_BONES JOGRE_BONES BIG_BONES ZOGRE_BONES SHAIKAHAN_BONES
	BABYDRAGON_BONES WYVERN_BONES DRAGON_BONES FAYRG_BONES LAVA_DRAGON_BONES RAURG_BONES DAGANNOTH_BONES OURG_BONES
	SUPERIOR_DRAGON_BONES WYRM_BONES DRAKE_BONES HYDRA_BONES FROST_DRAGON_BONES STRYKEWYRM_BONES_BURY
]]

local ASHES = "FIENDISH_ASHES VILE_ASHES MALICIOUS_ASHES ABYSSAL_ASHES INFERNAL_ASHES"

local SALVAGE = [[
	SORT_SMALL_SALVAGE SORT_FISHY_SALVAGE SORT_BARRACUDA_SALVAGE SORT_LARGE_SALVAGE SORT_PIRATE_SALVAGE
	SORT_MARTIAL_SALVAGE SORT_FREMENNIK_SALVAGE SORT_OPULENT_SALVAGE
]]

local ROBES_LEAVE_OUT = ASHES
	.. [[
	SMALL_LIMBS SMALL_SPINE SMALL_RIBS SMALL_PELVIS SMALL_SKULL SMALL_FOSSIL
	MEDIUM_LIMBS MEDIUM_SPINE MEDIUM_RIBS MEDIUM_PELVIS MEDIUM_SKULL MEDIUM_FOSSIL
	LARGE_LIMBS LARGE_SPINE LARGE_RIBS LARGE_PELVIS LARGE_SKULL LARGE_FOSSIL
	RARE_LIMBS RARE_SPINE RARE_RIBS RARE_PELVIS RARE_SKULL RARE_TUSK RARE_FOSSIL
	BIRD_EGG_RED BIRD_EGG_GREEN BIRD_EGG_BLUE
	CRAWLING_HAND COCKATRICE_HEAD BASILISK_HEAD KURASK_HEAD ABYSSAL_HEAD
	KBD_HEADS KQ_HEAD VORKATHS_HEAD ALCHEMICAL_HYDRA_HEADS
]]

local function pieces(head: number, body: number, legs: number, boots: number): { Types.Piece }
	return {
		{ key = "head", name = "Head", bonus = head },
		{ key = "body", name = "Body", bonus = body },
		{ key = "legs", name = "Legs", bonus = legs },
		{ key = "boots", name = "Boots", bonus = boots },
	}
end

local function outfit(key: string, name: string, skill: string, except: string?): Types.Modifier
	return {
		key = key,
		name = name,
		skill = skill,
		pieces = pieces(0.004, 0.008, 0.006, 0.002),
		set_bonus = 0.025,
		except = except and set(except),
	}
end

local modifiers: { Types.Modifier } = {
	{
		key = "zealot",
		name = "Zealot's robes",
		skill = "Prayer",
		pieces = pieces(0, 0, 0, 0),
		save_each = 0.0125,
		except = set(ROBES_LEAVE_OUT),
	},
	{ key = "demonic", name = "Demonic Offering (300%)", skill = "Prayer", xp = 3, only = set(ASHES), group = "ashes" },
	{
		key = "sinister",
		name = "Sinister Offering (300%)",
		skill = "Prayer",
		xp = 3,
		only = set(BONES),
		group = "bones",
	},
	{
		key = "gilded",
		name = "Lit gilded altar (350%)",
		skill = "Prayer",
		xp = 3.5,
		only = set(BONES),
		group = "bones",
	},
	{
		key = "ectofuntus",
		name = "Ectofuntus (400%)",
		skill = "Prayer",
		xp = 4,
		only = set(BONES),
		except = set("STRYKEWYRM_BONES_BURY"),
		group = "bones",
	},
	{
		key = "wilderness",
		name = "Wilderness altar (350%, saves half)",
		skill = "Prayer",
		xp = 3.5,
		save = 0.5,
		only = set(BONES),
		group = "bones",
	},
	outfit("farmer", "Farmer's outfit", "Farming"),
	outfit("carpenter", "Carpenter's outfit", "Construction", "LONG_BONE CURVED_BONE"),
	outfit("pyromancer", "Pyromancer outfit", "Firemaking"),
	{ key = "horizon", name = "Horizon's Lure (102.5%)", skill = "Sailing", xp = 1.025, only = set(SALVAGE) },
}

return modifiers
