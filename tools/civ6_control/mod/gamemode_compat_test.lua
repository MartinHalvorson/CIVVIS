-- Run with Lua 5.1. Regression coverage for Civ VI optional game modes and
-- top-mod compatibility in CivvisControlAgent.lua and CivvisControlAutoClose.lua.
local here = arg[0]:match("(.*)/[^/]*$") or "."

local checks, failures = 0, 0
local function check(label, got, want)
	checks = checks + 1
	if got ~= want then
		failures = failures + 1
		io.stderr:write(string.format("FAIL %s: got %s, want %s\n",
			label, tostring(got), tostring(want)))
	end
end

local function read(name)
	local f = assert(io.open(here .. "/" .. name, "r"))
	local text = f:read("*a")
	f:close()
	return text
end

-- Stub Civ VI globals cleanly for full-file load of CivvisControlAgent.lua.
local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local dramaticValue = false
local shuffleValue = false
local capabilities = {}
local zombieDeaths = 0
local everAliveMajors = 6
local heroEra = 2
local plotOwners = {}
local policyAvailable = {}
local policyUnlocked = {}
local policySlots = {}
local policyChanges = {}
local unitOps = {}
local productCalls = 0
local heroPurchases = {}

setmetatable(_G, { __index = function() return stub() end })
Automation = { Log = function() end }
CivvisControlConfig = { Play = false, Hotseat = true, HotseatSeats = { 0, 1 }, VictoryLane = "domination" }
GameConfiguration = {
	GetValue = function(key)
		if key == "GAMEMODE_DRAMATICAGES" then return dramaticValue end
		if key == "GAMEMODE_TREE_RANDOMIZER" then return shuffleValue end
		if key == "GAMEMODE_MONOPOLIES" then return 1 end
		return nil
	end,
	GetGameSpeedType = function() return 0 end,
}
Game = {
	GetCurrentGameTurn = function() return 50 end,
	GetLocalPlayer = function() return 0 end,
	GetProperty = function(_, key)
		if key == "GAME_NUMBER_OF_ZOMBIE_DEATHS" then return zombieDeaths end
		return nil
	end,
	GetEras = function() return { GetCurrentEra = function() return heroEra end } end,
}
PlayerManager = {
	GetWasEverAliveMajorsCount = function() return everAliveMajors end,
}
Map = {
	GetPlot = function(x, y)
		local owner = plotOwners[x .. "," .. y]
		if owner == nil then return nil end
		return { GetOwner = function() return owner end }
	end,
}

local diploActions = {
	DIPLOACTION_DECLARE_SURPRISE_WAR = { Index = 1 },
	DIPLOACTION_DECLARE_FORMAL_WAR = { Index = 2 },
	-- DIPLOACTION_DECLARE_GOLDEN_AGE_WAR intentionally absent (Dramatic Ages).
}
local govSlots = {
	[0] = { GovernmentSlotType = "SLOT_MILITARY", AllowsAnyPolicy = false },
	[1] = { GovernmentSlotType = "SLOT_GREAT_PERSON", AllowsAnyPolicy = true },
	[2] = { GovernmentSlotType = "SLOT_MOD_FLEX", AllowsAnyPolicy = 1 },
	[3] = { GovernmentSlotType = "SLOT_WILDCARD", AllowsAnyPolicy = true },
	SLOT_MILITARY = { GovernmentSlotType = "SLOT_MILITARY", AllowsAnyPolicy = false },
	SLOT_GREAT_PERSON = { GovernmentSlotType = "SLOT_GREAT_PERSON", AllowsAnyPolicy = true },
	SLOT_MOD_FLEX = { GovernmentSlotType = "SLOT_MOD_FLEX", AllowsAnyPolicy = 1 },
	SLOT_WILDCARD = { GovernmentSlotType = "SLOT_WILDCARD", AllowsAnyPolicy = true },
}
local policyRows = {
	{ Index = 1, Hash = 101, PolicyType = "POLICY_ISOLATIONISM", GovernmentSlotType = "SLOT_WILDCARD" },
	{ Index = 2, Hash = 102, PolicyType = "POLICY_AGOGE", GovernmentSlotType = "SLOT_MILITARY" },
	{ Index = 3, Hash = 103, PolicyType = "POLICY_URBAN_PLANNING", GovernmentSlotType = "SLOT_WILDCARD" },
	{ Index = 4, Hash = 104, PolicyType = "POLICY_MILITARY_INDUSTRIAL_COMPLEX", GovernmentSlotType = "SLOT_WILDCARD" },
	{ Index = 5, Hash = 105, PolicyType = "POLICY_LITERARY_TRADITION", GovernmentSlotType = "SLOT_GREAT_PERSON" },
}
local policiesTable = {}
for _, r in ipairs(policyRows) do
	policiesTable[r.Index] = r
	policiesTable[r.PolicyType] = r
end
setmetatable(policiesTable, {
	__call = function()
		local i = 0
		return function() i = i + 1; return policyRows[i] end
	end,
})
local policiesXp1 = {
	POLICY_ISOLATIONISM = { RequiresDarkAge = 1 },
	POLICY_MILITARY_INDUSTRIAL_COMPLEX = { RequiresGoldenAge = true },
}
local buildingGreatWorksRows = {
	-- BUILDING_BROADCAST_CENTER is intentionally omitted from GameInfo.Buildings
	-- to simulate a mod that deleted a building while leaving Building_GreatWorks.
	{ BuildingType = "BUILDING_BROADCAST_CENTER", GreatWorkSlotType = "GREATWORKSLOT_PRODUCT" },
	{ BuildingType = "BUILDING_STOCK_EXCHANGE", GreatWorkSlotType = "GREATWORKSLOT_PRODUCT" },
	{ BuildingType = "BUILDING_SEAPORT", GreatWorkSlotType = "GREATWORKSLOT_PRODUCT" },
}
local heroProgressions = {
	{ EraType = "ERA_MEDIEVAL", HeroClassType = "HEROCLASS_HERCULES", CombatStrength = 52, RangedCombatStrength = 0 },
}
local heroClasses = {
	{ Index = 1, HeroClassType = "HEROCLASS_HERCULES", UnitType = "UNIT_HERO_HERCULES" },
}
GameInfo = setmetatable({
	DiplomaticActions = diploActions,
	Capabilities = capabilities,
	GovernmentSlots = govSlots,
	Policies = policiesTable,
	Policies_XP1 = policiesXp1,
	Eras = { [2] = { EraType = "ERA_MEDIEVAL" } },
	Yields = { YIELD_FAITH = { Index = 5 } },
	HeroClassProgressions = function()
		local i = 0
		return function() i = i + 1; return heroProgressions[i] end
	end,
	HeroClasses = function()
		local i = 0
		return function() i = i + 1; return heroClasses[i] end
	end,
	Units = {
		UNIT_HERO_HERCULES = { Hash = 9001, Combat = 36, RangedCombat = 0 },
		UNIT_VAMPIRE = { Hash = 9002, Combat = 20, UseMaxMeleeTrainedStrength = true },
		UNIT_QUESTING_KNIGHT = { Hash = 9003, Combat = 34 },
		UNIT_MODE_ZOMBIE = { Hash = 9004, Combat = 20 },
		UNIT_SWORDSMAN = { Hash = 9005, Combat = 35 },
	},
	UnitOperations = {
		UNITOPERATION_SPY_ZOMBIFY = { Hash = 77701 },
	},
	Buildings = {
		BUILDING_STOCK_EXCHANGE = { Index = 31 },
		BUILDING_SEAPORT = { Index = 67 },
	},
	Building_GreatWorks = function()
		local i = 0
		return function() i = i + 1; return buildingGreatWorksRows[i] end
	end,
	GreatWorkSlotTypes = { [5] = { GreatWorkSlotType = "GREATWORKSLOT_PRODUCT" } },
	GreatWorks = { [10] = { GreatWorkObjectType = "GREATWORKOBJECT_PRODUCT", GreatWorkType = "GREATWORK_PRODUCT_SILK_3" } },
}, { __index = function() return stub() end })

UnitOperationTypes = { PARAM_X = "X", PARAM_Y = "Y" }
UnitManager = {
	GetUnit = function(_, id)
		if id == 42 then
			return { GetID = function() return 42 end }
		end
		return nil
	end,
	CanStartOperation = function(_, hash) return hash == 77701 end,
	RequestOperation = function(_, hash, params)
		unitOps[#unitOps + 1] = { hash = hash, x = params.X, y = params.Y }
	end,
}
CityCommandTypes = {
	PURCHASE = "purchase",
	PARAM_UNIT_TYPE = "unit",
	PARAM_YIELD_TYPE = "yield",
	PARAM_MILITARY_FORMATION_TYPE = "formation",
}
CityManager = {
	CanStartCommand = function() return true end,
	RequestCommand = function(city, cmd, params)
		heroPurchases[#heroPurchases + 1] = { city = city:GetID(), cmd = cmd, params = params }
	end,
}
-- Simulate GameCore MilitaryFormationTypes winning (no STANDARD_MILITARY_FORMATION).
MilitaryFormationTypes = { STANDARD_FORMATION = 11 }
PlayerOperations = {
	PARAM_PLAYER_ONE = "pid", PARAM_CITY_SRC = "from", PARAM_CITY_DEST = "to",
	PARAM_BUILDING_SRC = "a", PARAM_BUILDING_DEST = "b",
	PARAM_GREAT_WORK_INDEX = "instance", PARAM_SLOT = "slot",
	MOVE_GREAT_WORK = 71,
}
UI = {
	RequestPlayerOperation = function()
		productCalls = productCalls + 1
		return true
	end,
}

assert(loadfile(here .. "/CivvisControlAgent.lua"))()

-- 1. DRAMATICAGES-WAR-01: deleted DIPLOACTION_DECLARE_GOLDEN_AGE_WAR returns false
local queried = {}
local diplo = {
	IsDiplomaticActionValid = function(_, action)
		queried[action] = true
		return true
	end,
}
check("deleted Golden Age War returns false without querying engine",
	CivvisWarDeclarations.isValid(diplo, 3, "DECLARE_GOLDEN_AGE_WAR"), false)
check("deleted action was never queried", queried["DIPLOACTION_DECLARE_GOLDEN_AGE_WAR"], nil)
check("present Formal War still queries engine",
	CivvisWarDeclarations.isValid(diplo, 3, "DECLARE_FORMAL_WAR"), true)
check("present Formal War was queried", queried["DIPLOACTION_DECLARE_FORMAL_WAR"], true)

-- 2. ZOMBIE-SPY-01: SPY_ZOMBIFY refused on teammate and resolved via opHash on rival
plotOwners["4,5"] = 1
plotOwners["8,9"] = 2
check("SPY_ZOMBIFY allowed by default against independent hotseat seat",
	CivvisHotseatSpyRefused(0, "SPY_ZOMBIFY", 4, 5), false)
CivvisControlConfig.HotseatSpiesSpareSeats = true
check("SPY_ZOMBIFY refused against fellow hotseat seat when team sparing is enabled",
	CivvisHotseatSpyRefused(0, "SPY_ZOMBIFY", 4, 5), true)
check("SPY_ZOMBIFY allowed against rival",
	CivvisHotseatSpyRefused(0, "SPY_ZOMBIFY", 8, 9), false)
CivvisControlConfig.HotseatSpiesSpareSeats = nil
local okSpy, whySpy = CivvisApplyOrder({}, 0, {
	kind = "unit", subject = 42, verb = "SPY_ZOMBIFY", x = 8, y = 9,
}, 50)
check("SPY_ZOMBIFY resolves via opHash fallback", okSpy, true)
check("SPY_ZOMBIFY sent hash 77701", unitOps[1] and unitOps[1].hash, 77701)

-- 3. MODES-COMBAT-01 & ZOMBIE-STRENGTH-01: CivvisK.unitCombat across unit types
zombieDeaths = 47
everAliveMajors = 6
local function mkUnit(liveCombat)
	return { GetCombat = function() return liveCombat end }
end
check("Vampire reads live GetCombat",
	CivvisK.unitCombat(mkUnit(68), "UNIT_VAMPIRE", GameInfo.Units.UNIT_VAMPIRE), 68)
check("Questing Knight reads live GetCombat",
	CivvisK.unitCombat(mkUnit(54), "UNIT_QUESTING_KNIGHT", GameInfo.Units.UNIT_QUESTING_KNIGHT), 54)
check("Zombie adds zombieGrowth regardless of owner",
	CivvisK.unitCombat(mkUnit(20), "UNIT_MODE_ZOMBIE", GameInfo.Units.UNIT_MODE_ZOMBIE), 23)
check("Ordinary Swordsman Corps keeps static row.Combat (no double-count)",
	CivvisK.unitCombat(mkUnit(45), "UNIT_SWORDSMAN", GameInfo.Units.UNIT_SWORDSMAN), 35)
check("Hero uses HeroClassProgressions era strength",
	CivvisK.unitCombat(mkUnit(52), "UNIT_HERO_HERCULES", GameInfo.Units.UNIT_HERO_HERCULES), 52)

-- 4. SHUFFLE-LEAK-01: CivvisMenus.research_quote hides unrevealed techs in every game
local techObj = {
	IsTechRevealed = function(_, idx) return idx == 1 end,
	GetResearchCost = function(_, idx) return idx * 100 end,
	GetResearchProgress = function() return 0 end,
}
shuffleValue = false
check("an unrevealed tech has no quote without shuffle either",
	CivvisMenus.research_quote(techObj, { Index = 2, TechnologyType = "TECH_ASTROLOGY" }), nil)
check("a revealed tech is quoted without shuffle",
	CivvisMenus.research_quote(techObj, { Index = 1, TechnologyType = "TECH_MINING" }).c, 100)
shuffleValue = 1
check("shuffle hides unrevealed tech quote",
	CivvisMenus.research_quote(techObj, { Index = 2, TechnologyType = "TECH_ASTROLOGY" }), nil)
check("shuffle keeps revealed tech quote",
	CivvisMenus.research_quote(techObj, { Index = 1, TechnologyType = "TECH_MINING" }).c, 100)
shuffleValue = false
capabilities["CAPABILITY_TREE_RANDOMIZER"] = { Capability = "CAPABILITY_TREE_RANDOMIZER" }
check("CAPABILITY_TREE_RANDOMIZER also hides unrevealed tech quote",
	CivvisMenus.research_quote(techObj, { Index = 2, TechnologyType = "TECH_ASTROLOGY" }), nil)
capabilities["CAPABILITY_TREE_RANDOMIZER"] = nil
local hiddenTech = { Index = 2, TechnologyType = "TECH_ASTROLOGY" }
local priceReads = 0
local unknown = {
	GetResearchCost = function() priceReads = priceReads + 1; return 100 end,
	GetResearchProgress = function() priceReads = priceReads + 1; return 20 end,
}
shuffleValue = true
check("no reveal API gives no shuffled price", CivvisMenus.research_quote(unknown, hiddenTech), nil)
unknown.IsTechRevealed = function() return nil end
check("unknown visibility gives no shuffled price", CivvisMenus.research_quote(unknown, hiddenTech), nil)
unknown.IsTechRevealed = function() error("not ready") end
check("a reveal error gives no shuffled price", CivvisMenus.research_quote(unknown, hiddenTech), nil)
shuffleValue = false
local oldCapabilities = rawget(_G, "GameCapabilities")
GameCapabilities = { HasCapability = function(name) return name == "CAPABILITY_TREE_RANDOMIZER" end }
unknown.IsTechRevealed = function() return false end
check("live shuffle capability hides the price", CivvisMenus.research_quote(unknown, hiddenTech), nil)
check("hidden prices never reach the reader", priceReads, 0)
GameCapabilities = oldCapabilities

-- 5. POLICY-SLOTS-01: slot normalization + single-card isAvailable guard
check("SLOT_GREAT_PERSON normalizes to SLOT_WILDCARD",
	CivvisPolicy.slotType("SLOT_GREAT_PERSON"), "SLOT_WILDCARD")
check("custom AllowsAnyPolicy slot normalizes to SLOT_WILDCARD",
	CivvisPolicy.slotType("SLOT_MOD_FLEX"), "SLOT_WILDCARD")
check("SLOT_MILITARY stays SLOT_MILITARY",
	CivvisPolicy.slotType("SLOT_MILITARY"), "SLOT_MILITARY")

policySlots = {
	{ slotId = 1, held = -1 }, -- SLOT_GREAT_PERSON
	{ slotId = 2, held = -1 }, -- SLOT_MOD_FLEX (AllowsAnyPolicy = 1)
}
policyUnlocked = { [103] = true, [105] = true }
policyAvailable = { [103] = true, [105] = true }
policyChanges = {}
local culture = {
	GetCurrentGovernment = function() return 1 end,
	GetNumPolicySlots = function() return #policySlots end,
	GetNumPolicySlotsOpen = function() return 1 end,
	GetSlotType = function(_, i) return policySlots[i + 1].slotId end,
	GetSlotPolicy = function(_, i) return policySlots[i + 1].held end,
	IsPolicyUnlocked = function(_, h) return policyUnlocked[h] == true end,
	IsPolicyObsolete = function() return false end,
	IsPolicyBanned = function() return false end,
	CanPolicyBeSlotted = function(_, h) return policyAvailable[h] ~= false end,
	GetCostToUnlockPolicies = function() return 0 end,
	PolicyChangeMade = function() return false end,
	RequestPolicyChanges = function(_, clear, add)
		policyChanges[#policyChanges + 1] = { clear = clear, add = add }
	end,
}
local policyPlayer = { GetCulture = function() return culture end }
local okDeck, whyDeck = CivvisApplyOrder(policyPlayer, 0, {
	kind = "policy_deck", verb = "POLICY_URBAN_PLANNING,POLICY_LITERARY_TRADITION",
}, 50)
check("policy_deck seats wildcard + great-person cards into custom/GP wildcard slots",
	okDeck and whyDeck, "policy_deck")
check("policy_deck assigned both slots",
	policyChanges[1] and policyChanges[1].add[0] ~= nil and policyChanges[1].add[1] ~= nil, true)

policyAvailable[103] = false
local okSingleBlocked, whySingleBlocked = CivvisApplyOrder(policyPlayer, 0, {
	kind = "policy", verb = "POLICY_URBAN_PLANNING",
}, 51)
check("single-card policy rejects unavailable card", okSingleBlocked, false)
check("single-card unavailable reason", whySingleBlocked, "unavailable_POLICY_URBAN_PLANNING")

policyAvailable[103] = true
local okSingleFlex, whySingleFlex = CivvisApplyOrder(policyPlayer, 0, {
	kind = "policy", verb = "POLICY_URBAN_PLANNING",
}, 52)
check("single-card policy seats into SLOT_GREAT_PERSON / AllowsAnyPolicy slot", okSingleFlex, true)
check("single-card policy reason", whySingleFlex, "POLICY_URBAN_PLANNING")

-- 6. DRAMATICAGES-01: numeric GAMEMODE_DRAMATICAGES = 1 + new Golden Age cards + Dark Age avoidance
local source = read("CivvisControlAgent.lua")
local fillSrc = assert(source:match("(local function fillPolicies%(player%).-\nend)\n"))
local fillChunk = assert(loadstring(fillSrc .. "\nreturn fillPolicies"))
local fillEnv = setmetatable({
	cfg = CivvisControlConfig,
	CivvisPolicy = CivvisPolicy,
	GameInfo = GameInfo,
	GameConfiguration = GameConfiguration,
	try = function(fn, fb) local ok, v = pcall(fn); if ok then return v end; return fb end,
	CivvisK = { attempt = function(fn) return pcall(fn) end },
	emit = function() end,
}, { __index = _G })
setfenv(fillChunk, fillEnv)
local fillPolicies = fillChunk()

dramaticValue = 1
policySlots = { { slotId = 2, held = -1 } } -- custom AllowsAnyPolicy slot
policyUnlocked = { [101] = true, [103] = true, [104] = true }
policyAvailable = { [101] = true, [103] = true, [104] = true }
policyChanges = {}
check("numeric GAMEMODE_DRAMATICAGES=1 triggers Golden Age priority",
	fillPolicies(policyPlayer), "policies+1")
check("picks newly added POLICY_MILITARY_INDUSTRIAL_COMPLEX (104)",
	policyChanges[1] and policyChanges[1].add[0], 104)

dramaticValue = false
policySlots = { { slotId = 3, held = -1 } }
policyUnlocked = { [101] = true, [103] = true } -- 101 is Dark Age (first in table!), 103 is normal
policyAvailable = { [101] = true, [103] = true }
policyChanges = {}
check("fallback avoids Dark Age card when normal card fits",
	fillPolicies(policyPlayer), "policies+1")
check("picks non-Dark-Age POLICY_URBAN_PLANNING (103) over Dark Age 101",
	policyChanges[1] and policyChanges[1].add[0], 103)

policyUnlocked = { [101] = true } -- only Dark Age card available
policyChanges = {}
check("fallback still uses Dark Age card if nothing else fits",
	fillPolicies(policyPlayer), "policies+1")
check("falls back to Dark Age 101", policyChanges[1] and policyChanges[1].add[0], 101)

-- 7. HERO-HELDPROJECT-01: deferred build with (x, y) preserves :next and :next-plot
local heldPiece = assert(source:match("\n(\t\tif not immediateThreat and CivvisK%.heldProject%(current%) ~= nil then.-\n\t\tend\n)"))
local heldEnv = setmetatable({
	immediateThreat = false,
	current = 6004,
	cityId = 7,
	resolved = "DISTRICT_CAMPUS",
	row2 = { Hash = 5501 },
	x = 12, y = 8,
	civvisBuild = {},
	CivvisK = {
		heldProject = function() return "PROJECT_CREATE_HERO_HERCULES" end,
		heroes = { next = {} },
	},
}, { __index = _G })
local heldChunk = assert(loadstring(heldPiece))
setfenv(heldChunk, heldEnv)
local okHeld, whyHeld = heldChunk()
check("deferred district returns after_the_hero", okHeld and whyHeld, "after_the_hero")
check("deferred district preserves :next", heldEnv.civvisBuild["7:next"], "DISTRICT_CAMPUS")
check("deferred district preserves :next-plot",
	heldEnv.civvisBuild["7:next-plot"] and heldEnv.civvisBuild["7:next-plot"].x .. "," .. heldEnv.civvisBuild["7:next-plot"].y,
	"12,8")

-- 8. MONOPOLIES-STATE-01: productSlot skips missing BuildingType without crashing
local function makeProdCity(id, bldIndex)
	local blds = {
		HasBuilding = function(_, i) return i == bldIndex end,
		IsPillaged = function() return false end,
		GetNumGreatWorkSlots = function() return 3 end,
		GetGreatWorkSlotType = function() return 5 end,
		GetGreatWorkInSlot = function(_, i, s)
			if i == 31 then return s == 0 and 12 or -1 end
			return -1
		end,
		GetGreatWorkTypeFromIndex = function() return 10 end,
	}
	return { GetID = function() return id end, GetBuildings = function() return blds end }
end
local prodOwn = { [7] = makeProdCity(7, 31), [8] = makeProdCity(8, 67) }
local prodPlayer = { GetCities = function() return { FindID = function(_, id) return prodOwn[id] end } end }
local okProd, whyProd = CivvisApplyOrder(prodPlayer, 0, {
	kind = "move_product", subject = 7, verb = "GREATWORK_PRODUCT_SILK_3", x = 8, y = 12,
}, 55)
check("move_product skips orphaned Building_GreatWorks row safely", okProd and whyProd, "product_requested")
check("move_product called RequestPlayerOperation", productCalls, 1)

-- 9. HERO-RECALL-01: recallHero falls back to STANDARD_FORMATION and guards nil manager
local recallCity = {
	GetID = function() return 7 end,
	GetGold = function()
		return {
			GetPurchaseCost = function(_, _, _, formation)
				assert(formation == 11, "expected STANDARD_FORMATION fallback 11, got " .. tostring(formation))
				return 100
			end,
		}
	end,
}
local recallPlayer = {
	GetReligion = function() return { GetFaithBalance = function() return 500 end } end,
	GetCities = function() return { FindID = function(_, id) return id == 7 and recallCity or nil end } end,
}
check("recallHero returns nil safely when view.manager is nil",
	CivvisK.recallHero(recallPlayer, 0, 50, { era = 2, manager = nil, cities = {}, foes = {}, minors = {} }), nil)
CivvisK.heroPlaces = function() return { { worth = 300 } } end
local recalled = CivvisK.recallHero(recallPlayer, 0, 50, {
	era = 2, scale = 1,
	manager = {
		GetHeroClaimPlayer = function() return 0 end,
		GetHeroOriginCityID = function() return { id = 7 } end,
	},
	cities = {}, foes = {}, minors = {},
})
check("recallHero recalls Hercules using STANDARD_FORMATION fallback", recalled, "HERCULES")
check("recallHero passed formation 11", heroPurchases[1] and heroPurchases[1].params.formation, 11)

-- 10. MODES-POPUP-01: AutoClose + CivvisControl.modinfo cover DLC mode popups
local modinfo = read("CivvisControl.modinfo")
for _, popup in ipairs({ "CreateCorporationPopup", "HeroesPopup", "SecretSocietyPopup" }) do
	check("CivvisControl.modinfo registers " .. popup,
		modinfo:find("<LuaContext>" .. popup .. "</LuaContext>", 1, true) ~= nil, true)
end
local confirmed, closed = 0, 0
local closerEnv = setmetatable({
	CivvisControlConfig = { AnnouncementSeconds = 0, Hotseat = true, HotseatSeats = { 1 }, HotseatHumanSeats = { 0 }, HotseatCover = true },
	ContextPtr = {
		GetID = function() return "CreateCorporationPopup" end,
		IsHidden = function() return false end,
		SetUpdate = function() end,
	},
	UIManager = { IsInPopupQueue = function() return true end, DequeuePopup = function() end },
	Automation = { Log = function() end, GetTime = function() return 1 end },
	Game = { GetLocalPlayer = function() return 0 end },
	Events = { LocalPlayerTurnBegin = { Add = function() end } },
	LuaEvents = setmetatable({}, { __index = function() return { Add = function() end } end }),
	include = function() end,
	OnConfirm = function() confirmed = confirmed + 1 end,
	OnClose = function() closed = closed + 1 end,
	Close = function() end,
}, { __index = _G })
local closerChunk = assert(loadfile(here .. "/CivvisControlAutoClose.lua"))
setfenv(closerChunk, closerEnv)
closerChunk()
check("AutoClose CivvisCoverQueue.LEFT includes CreateCorporationPopup",
	closerEnv.CivvisCoverQueue.LEFT.CreateCorporationPopup, true)
check("AutoClose CivvisCoverQueue.LEFT includes HeroesPopup",
	closerEnv.CivvisCoverQueue.LEFT.HeroesPopup, true)
check("AutoClose CivvisCoverQueue.LEFT includes SecretSocietyPopup",
	closerEnv.CivvisCoverQueue.LEFT.SecretSocietyPopup, true)
closerEnv.CivvisCoverQueue.owner = 1
check("AutoClose leftBehind closes CreateCorporationPopup via OnClose",
	closerEnv.CivvisCoverQueue.leftBehind(), true)
check("AutoClose leftBehind never invokes OnConfirm as human", confirmed, 0)
check("AutoClose leftBehind invoked OnClose", closed, 1)

print(string.format("%d checks, %d failures", checks, failures))
os.exit(failures == 0 and 0 or 1)
