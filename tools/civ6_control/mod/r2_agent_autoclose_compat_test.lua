-- Round 2 compatibility regressions for CivvisControlAgent.lua and
-- CivvisControlAutoClose.lua (non-district Admiral water plots, custom speeds,
-- Heroes/Zombies guards, Secret Societies governor exclusion, BaseAbility &
-- missing Embrasure/Tech guards, Base/R&F CivvisPolicy.isAvailable, generic
-- DistrictReplaces, late-start peaceSentTurn, BBG domination victory, and
-- AutoClose chaining / CreateCorporationPopup cover safety / OnButton2).
-- Run from repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local checks, failures = 0, 0
local function check(label, got, want)
	checks = checks + 1
	if got ~= want then
		failures = failures + 1
		io.stderr:write(string.format("FAIL %s: got %s, want %s\n",
			label, tostring(got), tostring(want)))
	end
end

local function readSource(path)
	local f = assert(io.open(path, "rb"))
	local text = f:read("*a")
	f:close()
	return text
end

-- Extract the helper definitions from CivvisControlAgent.lua and load them in
-- an isolated Lua 5.1 sandbox so we test the actual production functions.
local agentSrc = readSource(here .. "/CivvisControlAgent.lua")

local function extractChunk(startPat, endPat)
	local s = assert(agentSrc:find(startPat, 1, true), "missing start: " .. startPat)
	local e = assert(agentSrc:find(endPat, s, true), "missing end: " .. endPat)
	return agentSrc:sub(s, e - 1)
end

-- 1. Agent helpers: replacesDistrict, speedMultiplier, CivvisPolicy.isAvailable,
--    governorPromotion, heroView/claimHero/recallHero, peaceSentTurn, admiralDeparture
do
	local replacesChunk = extractChunk("function CivvisK.replacesDistrict(name, base)", "CivvisK.PREFIX =")
	local policyChunk = extractChunk("CivvisPolicy.isAvailable = function(culture, hash)", "CivvisPolicy.slotType = function")
	local govChunk = extractChunk("function CivvisK.governorPromotion(governors, governor, wanted)", "-- What a city is CURRENTLY building")
	local peaceChunk = extractChunk("CivvisTrade.peaceSentTurn = function(pid, other, turn, give, get)", "-- The `deals` board")
	local heroViewChunk = extractChunk("function CivvisK.heroView(player, pid)", "function CivvisK.heroPlaces")
	local heroClaimChunk = extractChunk("function CivvisK.claimHero(player, pid, turn, view)", "function CivvisK.openHeroes")
	local admiralChunk = extractChunk("CivvisBoard.admiralDeparture = function(pid, unit, x, y, vision, ship)", "\tlocal function neighboringCity")

	local secretSocieties = { { GovernorType = "GOVERNOR_OWLS_OF_MINERVA" } }
	local cannotAssign = { { GovernorType = "GOVERNOR_VOIDSINGERS" } }
	local promoSets = {
		{ GovernorType = "GOVERNOR_OWLS_OF_MINERVA", GovernorPromotion = "GOVERNOR_PROMOTION_OWLS_OF_MINERVA_2" },
		{ GovernorType = "GOVERNOR_THE_BUILDER", GovernorPromotion = "GOVERNOR_PROMOTION_BUILDER_GUILDMASTER" },
		{ GovernorType = "GOVERNOR_THE_BUILDER", GovernorPromotion = "GOVERNOR_PROMOTION_ZONING_COMMISSIONER" },
	}
	local promos = {
		GOVERNOR_PROMOTION_OWLS_OF_MINERVA_2 = { GovernorPromotionType = "GOVERNOR_PROMOTION_OWLS_OF_MINERVA_2", Level = 1, BaseAbility = 0, Hash = 101 },
		GOVERNOR_PROMOTION_BUILDER_GUILDMASTER = { GovernorPromotionType = "GOVERNOR_PROMOTION_BUILDER_GUILDMASTER", Level = 1, BaseAbility = 1, Hash = 102 },
		GOVERNOR_PROMOTION_ZONING_COMMISSIONER = { GovernorPromotionType = "GOVERNOR_PROMOTION_ZONING_COMMISSIONER", Level = 2, BaseAbility = 0, Hash = 103 },
	}
	local districtReplaces = {
		{ ReplacesDistrictType = "DISTRICT_HARBOR", CivUniqueDistrictType = "DISTRICT_ACROPOLIS" },
		{ ReplacesDistrictType = "DISTRICT_ENCAMPMENT", CivUniqueDistrictType = "DISTRICT_LAVRA" },
	}
	local function iter(list)
		return function()
			local i = 0
			return function() i = i + 1; return list[i] end
		end
	end
	local env = setmetatable({
		cfg = { SoloSeat = true, VictoryLane = "science" },
		CivvisK = {
			guard = function(fn) pcall(fn) end,
			turnHere = function(t) return t - 195 end,
			heroEra = function() return 1 end,
			heroName = function(u) return u end,
			heroWorth = function() return 200 end,
			heroProject = function() return nil end,
			heroNearest = function() return 10 end,
			heroPlaces = function() return {} end,
			attempt = function(fn) fn(); return true end,
			heroes = { next = {} },
		},
		CivvisPolicy = {},
		CivvisTrade = {},
		CivvisBoard = {},
		CivvisSolo = {
			mail = function() return { turn = 200, items = { { type = "AGREEMENT", name = "MAKE_PEACE" } } } end,
		},
		ExposedMembers = {
			CivvisSoloTerms = function() return true end,
		},
		try = function(fn, fallback)
			local ok, val = pcall(fn)
			if ok then return val end
			return fallback
		end,
		Game = { GetHeroesManager = nil },
		GameConfiguration = { GetGameSpeedType = function() return 99999 end },
		GameInfo = {
			GameSpeeds = { [1] = { CostMultiplier = 0 } },
			DistrictReplaces = iter(districtReplaces),
			Districts = {
				[5] = { DistrictType = "DISTRICT_ACROPOLIS" },
			},
			SecretSocieties = iter(secretSocieties),
			GovernorsCannotAssign = iter(cannotAssign),
			GovernorPromotionSets = iter(promoSets),
			GovernorPromotions = promos,
			Governors = {
				[1] = { GovernorType = "GOVERNOR_OWLS_OF_MINERVA", Hash = 11 },
				[2] = { GovernorType = "GOVERNOR_THE_BUILDER", Hash = 12 },
			},
			HeroClasses = iter({}),
			Projects = {},
			Yields = { YIELD_FAITH = { Index = 1 } },
			Units = {},
		},
		Map = {
			GetPlot = function(x, y)
				if x == 1 then
					return { GetOwner = function() return 1 end, IsWater = function() return true end, GetDistrictType = function() return -1 end }
				end
				return { GetOwner = function() return 1 end, IsWater = function() return true end, GetDistrictType = function() return 5 end }
			end,
		},
		Players = {},
		PlayerManager = { GetAliveMajorIDs = function() return {} end, GetAliveMinorIDs = function() return {} end },
		eachCity = function() end,
		eachUnit = function() end,
	}, { __index = _G })

	local function loadInto(src, name)
		local fn = assert(loadstring(src, name))
		setfenv(fn, env)
		fn()
	end
	loadInto(replacesChunk, "replaces")
	loadInto(policyChunk, "policy")
	loadInto(govChunk, "gov")
	loadInto(peaceChunk, "peace")
	loadInto(heroViewChunk, "heroView")
	loadInto(heroClaimChunk, "heroClaim")
	-- Wrap admiralDeparture prefix so it returns "passed_harbor_check" after the district guard.
	loadInto(admiralChunk .. "\n\treturn 'passed_harbor_check';\nend;", "admiral")

	-- F-13: replacesDistrict
	check("F-13: replacesDistrict matches modded Harbor replacement",
		env.CivvisK.replacesDistrict("DISTRICT_ACROPOLIS", "DISTRICT_HARBOR"), true)
	check("F-13: replacesDistrict matches modded Encampment replacement",
		env.CivvisK.replacesDistrict("DISTRICT_LAVRA", "DISTRICT_ENCAMPMENT"), true)
	check("F-13: replacesDistrict rejects non-matching base",
		env.CivvisK.replacesDistrict("DISTRICT_LAVRA", "DISTRICT_HARBOR"), false)

	-- F-03: speedMultiplier, heroView, claimHero
	check("F-03: missing GameSpeed falls back to 100", env.CivvisK.speedMultiplier(), 100)
	env.GameConfiguration.GetGameSpeedType = function() return 1 end -- CostMultiplier = 0
	check("F-03: zero CostMultiplier falls back to 100", env.CivvisK.speedMultiplier(), 100)
	local view = env.CivvisK.heroView({ GetDiplomacy = function() return nil end }, 1)
	check("F-03: heroView handles missing GetHeroesManager", view.manager, nil)
	check("F-03: heroView scale is 1.0 on invalid speed", view.scale, 1.0)
	check("F-03: claimHero returns nil when manager is nil", env.CivvisK.claimHero({}, 1, 10, view), nil)

	-- F-12: CivvisPolicy.isAvailable on Base Game / R&F vs GS
	local baseCulture = {
		IsPolicyObsolete = function() return false end,
		IsPolicyUnlocked = function(_, h) return h == 7 end,
	}
	check("F-12: Base/R&F unlocked policy returns true", env.CivvisPolicy.isAvailable(baseCulture, 7), true)
	check("F-12: Base/R&F locked policy returns false", env.CivvisPolicy.isAvailable(baseCulture, 8), false)
	local gsCulture = {
		IsPolicyObsolete = function() return false end,
		IsPolicyBanned = function(_, h) return h == 9 end,
		CanPolicyBeSlotted = function(_, h) return h == 7 or h == 9 end,
	}
	check("F-12: GS allowed policy returns true", env.CivvisPolicy.isAvailable(gsCulture, 7), true)
	check("F-12: GS banned policy returns false", env.CivvisPolicy.isAvailable(gsCulture, 9), false)
	local partialGs = {
		IsPolicyObsolete = function() return false end,
		IsPolicyBanned = function() return nil end,
		CanPolicyBeSlotted = function() return true end,
	}
	check("F-12: GS non-boolean IsPolicyBanned returns nil", env.CivvisPolicy.isAvailable(partialGs, 7), nil)

	-- F-04: governorPromotion excludes Secret Societies and BaseAbility=1
	local govObj = {
		GetGovernorList = function()
			return true, { { GetType = function() return 1 end }, { GetType = function() return 2 end } }
		end,
		CanEarnPromotion = function() return true end,
	}
	local chosen = env.CivvisK.governorPromotion(govObj, { GovernorType = "GOVERNOR_THE_EDUCATOR", Hash = 13 }, "MISSING_PROMO")
	check("F-04: Secret Society excluded and BaseAbility=1 skipped",
		chosen and chosen.promotion.GovernorPromotionType, "GOVERNOR_PROMOTION_ZONING_COMMISSIONER")

	-- SOLO-LATE-001: peaceSentTurn converts offer.turn via turnHere
	local peaceGive = { { type = "AGREEMENT", name = "MAKE_PEACE" } }
	local peaceGet = { { type = "AGREEMENT", name = "MAKE_PEACE" } }
	check("SOLO-LATE-001: peaceSentTurn uses counted turn (200->5 < 6)",
		env.CivvisTrade.peaceSentTurn(1, 2, 6, peaceGive, peaceGet), 5)

	-- F-01: admiralDeparture nil-guards non-district water plots & supports modded Harbor replacements
	local vis = { IsVisible = function() return true end }
	local openSeaUnit = { GetX = function() return 1 end, GetY = function() return 1 end }
	check("F-01: open water plot (GetDistrictType == -1) returns nil cleanly",
		env.CivvisBoard.admiralDeparture(1, openSeaUnit, 3, 3, vis, nil), nil)
	local moddedHarborUnit = { GetX = function() return 2 end, GetY = function() return 2 end }
	check("F-01: modded Harbor replacement recognized",
		env.CivvisBoard.admiralDeparture(1, moddedHarborUnit, 3, 3, vis, nil), "passed_harbor_check")
end

-- 2. F-10, F-11, SOLO-VICT-01: source-level assertions on CivvisControlAgent.lua
do
	check("F-10: exportState checks promotion.BaseAbility (not promotionSet.BaseAbility)",
		agentSrc:find("promotionSet.BaseAbility", 1, true), nil)
	check("F-10: exportState checks promotion.BaseAbility == true",
		agentSrc:find("promotion.BaseAbility == true", 1, true) ~= nil, true)
	check("F-11: GOVERNOR_PROMOTION_EMBRASURE nil-guarded before .Hash",
		agentSrc:find('if promotion == nil then return nil; end', 1, true) ~= nil, true)
	check("F-11: leadSociety guards GameInfo.Technologies[worth]",
		agentSrc:find('local tech = GameInfo.Technologies and GameInfo.Technologies[worth];', 1, true) ~= nil, true)
	check("SOLO-VICT-01: agent supports BBG VICTORY_TRADITIONAL_DOMINATION",
		agentSrc:find('VICTORY_TRADITIONAL_DOMINATION', 1, true) ~= nil, true)
end

-- 3. F-05, F-06, F-07, F-08: CivvisControlAutoClose.lua behavior
do
	local function loadAutoClose(contextName, availableScripts, extraGlobals)
		local included = {}
		local env = setmetatable({
			CivvisControlConfig = { Play = true, Hotseat = true, HotseatSeats = { 1 }, HotseatHumanSeats = { 0 } },
			ContextPtr = {
				GetID = function() return contextName end,
				IsHidden = function() return false end,
				SetUpdate = function() end,
				SetShutdown = function() end,
			},
			Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 5 end },
			UIManager = { IsInPopupQueue = function() return false end, DequeuePopup = function() end },
			Events = setmetatable({}, { __index = function() return { Add = function() end } end }),
			LuaEvents = setmetatable({}, { __index = function() return { Add = function() end } end }),
			Automation = { Log = function() end, GetTime = function() return 1 end },
		}, { __index = _G })
		for k, v in pairs(extraGlobals or {}) do env[k] = v end
		env.include = function(name)
			included[#included + 1] = name
			local fn = availableScripts[name]
			if fn then fn(env) end
		end
		local chunk = assert(loadfile(here .. "/CivvisControlAutoClose.lua"))
		setfenv(chunk, env)
		chunk()
		return env, included
	end

	-- F-06: DiplomacyActionView chains MPH when Quick Deals is absent.
	local _, mphInc = loadAutoClose("DiplomacyActionView", {
		diplomacyactionview_MPH = function(e) e.OnClose = function() end end,
	})
	check("F-06: DiplomacyActionView tries QD then MPH", table.concat(mphInc, ","), "diplomacyactionview_qd,diplomacyactionview_MPH")

	-- F-07: DiplomacyActionView falls back to Expansion1 in Rise & Fall.
	local _, rfInc = loadAutoClose("DiplomacyActionView", {
		DiplomacyActionView_Expansion1 = function(e) e.OnClose = function() end end,
	})
	check("F-07: DiplomacyActionView falls back to Expansion1 in R&F",
		table.concat(rfInc, ","),
		"diplomacyactionview_qd,diplomacyactionview_MPH,DiplomacyActionView_Expansion2,DiplomacyActionView_Expansion1")

	-- F-06: TradeOverview chains BBG tradeoverview_bbg.
	local _, bbgInc = loadAutoClose("TradeOverview", {
		tradeoverview_bbg = function(e) e.OnClose = function() end end,
	})
	check("F-06: TradeOverview chains tradeoverview_bbg", table.concat(bbgInc, ","), "tradeoverview_bbg")

	-- F-08: OnButton2 alone satisfies haveScreen() (no fallback include of NAME).
	local _, btn2Inc = loadAutoClose("TradeOverview", {
		tradeoverview_bbg = function(e) e.OnButton2 = function() end end,
	})
	check("F-08: OnButton2 satisfies haveScreen() without redundant base include", table.concat(btn2Inc, ","), "tradeoverview_bbg")

	-- F-05: CreateCorporationPopup closeLeft calls OnClose (NEVER OnConfirm) and RockBandPopup is in LEFT.
	local confirmed, closed = 0, 0
	local corpEnv = loadAutoClose("CreateCorporationPopup", {
		CreateCorporationPopup = function(e)
			e.OnConfirm = function() confirmed = confirmed + 1 end
			e.OnClose = function() closed = closed + 1 end
		end,
	})
	check("F-05: RockBandPopup is in CivvisCoverQueue.LEFT", corpEnv.CivvisCoverQueue.LEFT.RockBandPopup, true)
	corpEnv.CivvisCoverQueue.closeLeft()
	check("F-05: CreateCorporationPopup closeLeft never calls OnConfirm", confirmed, 0)
	check("F-05: CreateCorporationPopup closeLeft calls OnClose", closed, 1)
end

print(string.format("r2_agent_autoclose_compat_test: %d checks, %d failures", checks, failures))
os.exit(failures == 0 and 0 or 1)
