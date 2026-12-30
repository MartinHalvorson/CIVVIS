-- Round 2 compatibility regressions for Workshop CIVVIS AI fix Lua scripts
-- and CivvisHotseatHandicap.lua. Run from repository root under Lua 5.1.
local function eq(actual, expected, label)
	assert(actual == expected, (label and (label .. ": ") or "") .. tostring(actual) .. " ~= " .. tostring(expected))
end

local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local payload = dofile("tools/civ6_control/mod_test_payload.lua")("rivals")

local function readSource(path)
	local file = assert(io.open(path, "rb"))
	local text = file:read("*a")
	file:close()
	return text
end

-- 1. Work.lua: foundPantheon safe on missing/custom GameSpeed & GlobalParameters,
--    walk() never teleports across water straits or crashes on nil plots/river cost,
--    leadSettlers() handles nil goal plot.
do
	local workSrc = readSource("tools/civ6_control/rivals/Work.lua")
	local harness = workSrc .. "\nreturn { stepCost = stepCost, walk = walk, foundPantheon = foundPantheon, leadSettlers = leadSettlers }\n"
	local placed, foundedPantheon
	local plots = {}
	local function mkPlot(idx, x, y, water, units)
		local p = {
			_units = units or {},
			GetIndex = function() return idx end,
			GetX = function() return x end,
			GetY = function() return y end,
			IsWater = function() return water end,
			IsCity = function() return false end,
			IsRoutePillaged = function() return false end,
			GetRouteType = function() return -1 end,
			GetMovementCost = function() return 1 end,
			IsRiverCrossingToPlot = function() return true end,
			GetOwner = function() return 1 end,
			GetFeatureType = function() return -1 end,
			GetTerrainType = function() return -1 end,
			GetResourceType = function() return -1 end,
		}
		plots[idx] = p
		plots[x .. "," .. y] = p
		return p
	end
	local friendly = { GetOwner = function() return 1 end }
	mkPlot(0, 0, 0, false, {})
	mkPlot(1, 1, 0, true, { friendly })  -- 1-hex water strait occupied by friendly ship
	mkPlot(2, 2, 0, false, {})           -- free land across the strait
	mkPlot(3, 0, 1, false, { friendly }) -- occupied friendly land
	mkPlot(4, 1, 1, false, {})           -- free land adjacent

	local env = {
		ipairs = ipairs, pairs = pairs, math = math, tonumber = tonumber, unpack = unpack,
		GlobalParameters = {}, -- MOVEMENT_RIVER_COST & RELIGION_PANTHEON_MIN_FAITH absent
		GameConfiguration = { GetGameSpeedType = function() return 999999 end }, -- custom/missing hash
		GameInfo = {
			Routes = {},
			GlobalParameters = {},
			GameSpeeds = {},
			Improvement_ValidResources = function() return function() end end,
			Features = {}, Terrains = {}, Resources = {}, Technologies = {},
			Beliefs = {
				BELIEF_RELIGIOUS_SETTLEMENTS = { Index = 7, BeliefClassType = "BELIEF_CLASS_PANTHEON" },
			},
		},
		Map = {
			GetPlot = function(x, y) return plots[x .. "," .. y] end,
			GetPlotByIndex = function(i) return plots[i] end,
			GetPlotXYWithRangeCheck = function() return nil end,
		},
		Units = {
			GetUnitsInPlot = function(p) return p._units end,
		},
		UnitManager = {
			MoveUnit = function() end, -- blocked on occupied tile
			PlaceUnit = function(u, x, y) placed = { x = x, y = y }; u._x, u._y = x, y end,
			FinishMoves = function() end,
			Kill = function() end,
		},
		Game = {
			GetReligion = function()
				return {
					IsInSomePantheon = function() return false end,
					FoundPantheon = function(_, pid, idx) foundedPantheon = { pid = pid, idx = idx } end,
				}
			end,
		},
		ExposedMembers = {
			CivvisRivalsSettle = function()
				return { { unit = 10, steps = {}, goal = 777777 } } -- nil goal plot
			end,
		},
	}
	local fn = assert(loadstring(harness, "Work.lua"))
	setfenv(fn, env)
	local work = fn()

	-- River crossing fallback when GlobalParameters.MOVEMENT_RIVER_COST is nil.
	eq(work.stepCost(plots[0], plots[4]), 3, "stepCost river fallback")

	-- Land unit must NEVER teleport across an occupied 1-hex water strait.
	local function mkUnit(x, y, moves)
		return {
			_x = x, _y = y, _moves = moves,
			GetOwner = function() return 1 end,
			GetX = function(s) return s._x end,
			GetY = function(s) return s._y end,
			GetMovesRemaining = function(s) return s._moves end,
			GetMaxMoves = function() return 4 end,
			HasMovedIntoZOC = function() return false end,
			ChangeMovesRemaining = function(s, d) s._moves = s._moves + d end,
		}
	end
	placed = nil
	local u1 = mkUnit(0, 0, 4)
	eq(work.walk(u1, { 1, 2 }, true), false, "walk blocked by water strait")
	eq(placed, nil, "no PlaceUnit across 1-hex water strait")

	-- Land -> occupied land -> occupied water -> free land must also refuse teleport.
	placed = nil
	local u2 = mkUnit(0, 0, 4)
	eq(work.walk(u2, { 3, 1, 2 }, true), false, "walk blocked after intermediate water")
	eq(placed, nil, "no PlaceUnit after land-water-land")

	-- Normal land -> occupied friendly land -> free land still passes through.
	placed = nil
	local u3 = mkUnit(0, 0, 6)
	eq(work.walk(u3, { 3, 4 }, true), true, "walk passes friendly land unit")
	assert(placed and placed.x == 1 and placed.y == 1, "PlaceUnit succeeded on free land")

	-- Out-of-range plot index in steps does not crash.
	placed = nil
	local u4 = mkUnit(0, 0, 6)
	eq(work.walk(u4, { 3, 99999 }, true), false, "walk handles nil intermediate plot")
	eq(placed, nil, "no PlaceUnit on nil plot")

	-- foundPantheon survives missing GameSpeed hash and missing RELIGION_PANTHEON_MIN_FAITH.
	local pantheonPlayer = {
		GetID = function() return 1 end,
		GetReligion = function()
			return {
				GetPantheon = function() return -1 end,
				CanCreatePantheon = function() return true end,
				GetFaithBalance = function() return 25 end,
			}
		end,
		GetCities = function() return { GetCount = function() return 1 end, Members = function() return ipairs({}) end } end,
	}
	foundedPantheon = nil
	work.foundPantheon(pantheonPlayer, "holy")
	assert(foundedPantheon and foundedPantheon.idx == 7, "foundPantheon succeeded with fallback speed & minFaith")

	-- Nil CostMultiplier on a valid GameSpeed row also falls back safely.
	env.GameInfo.GameSpeeds[999999] = { CostMultiplier = nil }
	foundedPantheon = nil
	work.foundPantheon(pantheonPlayer, "holy")
	assert(foundedPantheon and foundedPantheon.idx == 7, "foundPantheon handles nil CostMultiplier")

	-- leadSettlers handles nil goal plot without throwing.
	local settler = mkUnit(0, 0, 2)
	local settlePlayer = {
		GetID = function() return 1 end,
		GetUnits = function() return { FindID = function(_, id) return id == 10 and settler or nil end } end,
		GetCities = function() return { GetCount = function() return 1 end } end,
	}
	work.leadSettlers(settlePlayer)
end

-- 2. CivvisReport.lua + Governors.lua + Governments.lua: network multiplayer must clear
--    and never publish ExposedMembers.CivvisRivalsGovernors / CivvisRivalsGovernments.
do
	local staleGov, staleGovs = function() end, function() end
	local shared = {
		CivvisRivalsGovernors = staleGov,
		CivvisRivalsGovernments = staleGovs,
	}
	local env = {
		ipairs = ipairs, pairs = pairs, next = next, pcall = pcall, select = select,
		type = type, tonumber = tonumber, tostring = tostring, unpack = unpack,
		math = math, string = string, table = table,
		ExposedMembers = shared,
		GameConfiguration = {
			IsAnyMultiplayer = function() return true end,
			IsHotseat = function() return false end,
			GetValue = function(k) if k == "CIVVIS_LINEUP" then return "site" end end,
		},
		Game = { GetCurrentGameTurn = function() return 1 end, GetLocalPlayer = function() return 0 end, GetProperty = function() end },
		GameInfo = setmetatable({}, { __index = function() return setmetatable({}, { __call = function() return function() end end }) end }),
		GlobalParameters = {},
		PlayerConfigurations = {},
		PlayerManager = { GetAliveMajors = function() return {} end, GetWasEverAliveMajors = function() return {} end },
		Players = {},
		ContextPtr = {
			SetHide = function() end, IsHidden = function() return true end, SetInputHandler = function() end,
			LookUpControl = function() return nil end,
		},
		Controls = setmetatable({}, { __index = function()
			return { SetHide = function() end, IsHidden = function() return true end, RegisterCallback = function() end, SetText = function() end,
				SetToolTipString = function() end, ChangeParent = function() end }
		end }),
		Events = setmetatable({}, { __index = function() return { Add = function() end } end }),
		LuaEvents = setmetatable({}, { __index = function() return { Add = function() end } end }),
		Mouse = { eLClick = 1 },
		KeyEvents = { KeyUp = 1 },
		Keys = { VK_ESCAPE = 27 },
	}
	local fn = assert(loadstring(payload["CivvisReport.lua"], "CivvisReport.lua"))
	setfenv(fn, env)
	fn()
	eq(shared.CivvisRivalsGovernors, nil, "network MP clears CivvisRivalsGovernors")
	eq(shared.CivvisRivalsGovernments, nil, "network MP clears CivvisRivalsGovernments")
end

-- 3. PlayerElo.lua: defeat while alive with 0 met rivals must not inflate Elo.
do
	local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
	local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"))
	file:close()
	local r2Env = assert(loadstring(setup .. "\nreturn { world = world, report = report, constant = constant }"))()
	local function runDefeat(meetAll)
		local row = r2Env.world("site")
		row.turn = 100
		row.info.GameSpeeds = { [1] = { CostMultiplier = 50 } }
		row.info.Eras = { [0] = { EraType = "ERA_ANCIENT" } }
		row.info.Difficulties = { [-44] = { DifficultyType = "DIFFICULTY_PRINCE" } }
		row.info.Projects = {}
		row.env.GameConfiguration.GetGameSpeedType = r2Env.constant(1)
		row.env.GameConfiguration.GetStartEra = r2Env.constant(0)
		row.env.GameConfiguration.GetStartTurn = r2Env.constant(1)
		row.env.YieldTypes = { PRODUCTION = 0 }
		for i = 0, 5 do
			row.players[i].GetTeam = r2Env.constant(10 + i)
			row.players[i].GetScore = r2Env.constant(i == 0 and 300 or 800)
			row.players[i].stats = {
				GetMilitaryStrength = r2Env.constant(i == 0 and 100 or 400),
				GetNumTechsResearched = r2Env.constant(i == 0 and 15 or 30),
				GetDiplomaticVictoryPoints = r2Env.constant(0),
				GetScienceVictoryPoints = r2Env.constant(0),
				GetScienceVictoryPointsTotalNeeded = r2Env.constant(50),
				GetNumProjectsAdvanced = r2Env.constant(0),
			}
			row.players[i].GetStats = r2Env.constant(row.players[i].stats)
			row.players[i].GetTreasury = r2Env.constant({
				GetGoldYield = r2Env.constant(i == 0 and 30 or 100),
				GetTotalMaintenance = r2Env.constant(5),
			})
			row.players[i].GetTechs = r2Env.constant({ GetScienceYield = r2Env.constant(i == 0 and 40 or 120) })
			row.players[i].GetCulture = r2Env.constant({
				GetCultureYield = r2Env.constant(i == 0 and 35 or 110),
				GetStaycationers = r2Env.constant(20),
				GetTouristsTo = r2Env.constant(0),
			})
			row.players[i].GetCities = r2Env.constant({
				Members = function()
					local list = {}
					for c = 1, (i == 0 and 4 or 8) do
						list[c] = { GetYield = r2Env.constant(15) }
					end
					return ipairs(list)
				end,
			})
			row.players[i].GetDiplomacy = r2Env.constant({
				HasMet = function(_, other) return meetAll and other ~= i end,
			})
			row.env.PlayerConfigurations[i] = { GetHandicapTypeID = r2Env.constant(-44) }
		end
		row.env.Game.GetWinningTeam = r2Env.constant(11)
		local finalText
		local ui = setmetatable({
			ContextPtr = {
				SetHide = function() end, IsHidden = function() return true end, SetInputHandler = function() end, SetShutdown = function() end,
				LookUpControl = function(_, path)
					if path == "/InGame/EndGameMenu/MainPanel" then return {} end
					return { CalculateSize = function() end }
				end,
			},
			Controls = setmetatable({
				FinalElo = {
					SetHide = function() end, IsHidden = function() return true end, ChangeParent = function() end,
					SetText = function(_, t) finalText = t end,
					SetToolTipString = function() end,
				},
			}, { __index = function()
				return { SetHide = function() end, IsHidden = function() return true end, RegisterCallback = function() end, SetText = function() end,
					SetToolTipString = function() end, ChangeParent = function() end, CalculateSize = function() end }
			end }),
			Events = setmetatable({
				TeamVictory = { Add = function(fn) row._victory = fn end },
			}, { __index = function() return { Add = function() end } end }),
			LuaEvents = setmetatable({}, { __index = function() return { Add = function() end } end }),
			Mouse = { eLClick = 1 }, KeyEvents = { KeyUp = 1 }, Keys = { VK_ESCAPE = 27 },
		}, { __index = row.env })
		ui.GameConfiguration = setmetatable({ IsHotseat = r2Env.constant(false) }, { __index = row.env.GameConfiguration })
		setfenv(assert(loadstring(r2Env.report, "CivvisReport.lua")), ui)()
		row._victory(11)
		return assert(tonumber(finalText and finalText:match("(%d+)$")), "expected FinalElo")
	end
	local eloMet0 = runDefeat(false)
	local eloMet5 = runDefeat(true)
	assert(eloMet0 <= eloMet5, "met=0 defeat Elo (" .. eloMet0 .. ") must not inflate above met=5 (" .. eloMet5 .. ")")
end

-- 4. Cities.lua: claimStatue honors PrereqTech and cleared PrereqCivic.
do
	local text = assert(payload["CivvisReport.lua"]:match(
		"(local [%w, ]*train, [%w, ]*directCities\ndo\n.-\nfunction directCities%(id, lane, job, support[, %w]*%).-\nend\nend\n)"))
	local statueOrders = {}
	local hasTech = false
	local statueRow = { BuildingType = "BUILDING_STATUE_LIBERTY", Index = 50, Hash = -500, PrereqTech = "TECH_STEAM_POWER", PrereqCivic = nil, Cost = 1240, IsWonder = true }
	local env = {
		ipairs = ipairs, pairs = pairs, math = math, tonumber = tonumber, tostring = tostring, type = type, table = table,
		read = function(obj, method, fallback, ...)
			if obj and obj[method] then return obj[method](obj, ...) end
			return fallback
		end,
		Game = { GetCurrentGameTurn = function() return 100 end },
		GameConfiguration = { GetGameSpeedType = function() return 1 end },
		GameInfo = {
			GameSpeeds = { [1] = { CostMultiplier = 50 } },
			Districts = setmetatable({}, { __call = function() return function() end end }),
			DistrictReplaces = function() return function() end end,
			Buildings = { BUILDING_STATUE_LIBERTY = statueRow },
			Civics = {},
			Technologies = { TECH_STEAM_POWER = { Index = 40 } },
			Yields = { YIELD_PRODUCTION = { Index = 1 }, YIELD_GOLD = { Index = 2 } },
			Terrains = { TERRAIN_COAST = { Index = 77 } },
			Resources = {}, Units = {}, Projects = {},
		},
		CityOperationTypes = {
			BUILD = 1, PARAM_BUILDING_TYPE = "PARAM_BUILDING_TYPE",
			PARAM_INSERT_MODE = "PARAM_INSERT_MODE", VALUE_REPLACE_AT = 1,
			PARAM_QUEUE_DESTINATION_LOCATION = "PARAM_QUEUE_DESTINATION_LOCATION",
		},
		CityOperationResults = {},
		CityProductionDirectives = { TRAIN = 0 },
		DirectionTypes = { NUM_DIRECTION_TYPES = 6 },
		Map = {
			GetPlot = function() return { GetX = function() return 1 end, GetY = function() return 1 end, GetOwner = function() return 1 end } end,
			GetAdjacentPlot = function() return nil end,
		},
		CityManager = {
			RequestOperation = function(_, op, params)
				statueOrders[#statueOrders + 1] = params
			end,
		},
		Players = {},
		PlayerManager = {},
	}
	local city = {
		GetID = function() return 1 end, GetOwner = function() return 1 end,
		GetX = function() return 1 end, GetY = function() return 1 end,
		GetYield = function() return 100 end,
		GetBuildings = function() return { HasBuilding = function() return false end } end,
		GetBuildQueue = function()
			return {
				GetCurrentProductionTypeHash = function() return 0 end,
				GetBuildingCost = function() return 1240 end,
				GetBuildingProgress = function() return 0 end,
				CanProduce = function(_, hash) return hash == statueRow.Hash end,
				HasBeenPlaced = function() return true end,
			}
		end,
	}
	local player = {
		GetID = function() return 1 end,
		GetCulture = function() return { HasCivic = function() return false end } end,
		GetTechs = function() return { HasTech = function(_, idx) return hasTech and idx == 40 end } end,
		GetCities = function() return { Members = function() return ipairs({ city }) end } end,
	}
	env.PlayerManager.GetAliveMajors = function() return { player } end
	local chunk = assert(loadstring(text:gsub("\nend\n$", "\nreturn claimStatue\nend\n"), "Cities.lua"))
	setfenv(chunk, env)
	local claimStatue = chunk()
	claimStatue(player, {}, false, true)
	eq(#statueOrders, 0, "Statue with PrereqTech blocked before tech researched")
	hasTech = true
	claimStatue(player, {}, false, true)
	eq(#statueOrders, 1, "Statue with PrereqTech ordered once researched")
	statueRow.PrereqTech = nil
	statueOrders = {}
	claimStatue(player, {}, false, true)
	eq(#statueOrders, 1, "Statue with cleared PrereqCivic and PrereqTech ordered when buildable")
end

-- 5. CivvisRivals.lua: custom Deity++ difficulty does not collapse to 0, and
--    missing GameInfo.Notifications entry does not crash or mark warnedKey.
do
	local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
	local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"))
	file:close()
	local r2Env = assert(loadstring(setup .. "\nreturn { world = world, constant = constant }"))()
	-- Custom Deity++ difficulty on 3-major map maps to difficulty=7 (Culture opening)
	local row = r2Env.world("jack")
	row.difficulty = "DIFFICULTY_DEITY_PLUS"
	row.info.Difficulties = {
		DIFFICULTY_DEITY_PLUS = { DifficultyType = "DIFFICULTY_DEITY_PLUS", Index = 8 },
		DIFFICULTY_KING = { DifficultyType = "DIFFICULTY_KING", Index = 4 },
	}
	row.env.PlayerManager.GetWasEverAliveMajors = r2Env.constant({ row.players[0], row.players[1], row.players[2] })
	row.env.PlayerManager.GetAliveMajors = r2Env.constant({ row.players[0], row.players[1], row.players[2] })
	row:start(1)
	local mem = row.players[1].properties.CivvisRivalsMemory1 or ""
	assert(mem:match("^jack|tourist|"), "Deity++ (Index=8) should map to difficulty=7 Culture opening, got " .. mem)

	-- Stock King (Index=4) remains below Emperor threshold (0).
	local kingRow = r2Env.world("jack")
	kingRow.difficulty = "DIFFICULTY_KING"
	kingRow.info.Difficulties = { DIFFICULTY_KING = { DifficultyType = "DIFFICULTY_KING", Index = 4 } }
	kingRow.env.PlayerManager.GetWasEverAliveMajors = r2Env.constant({ kingRow.players[0], kingRow.players[1], kingRow.players[2] })
	kingRow.env.PlayerManager.GetAliveMajors = r2Env.constant({ kingRow.players[0], kingRow.players[1], kingRow.players[2] })
	kingRow:start(1)
	local kmem = kingRow.players[1].properties.CivvisRivalsMemory1 or ""
	assert(kmem:match("^jack|swing|"), "King (Index=4) must stay unchanged (swing), got " .. kmem)

	-- Missing notification row in warn() must not crash or stamp CivvisRivalsWarned1.
	local wrow = r2Env.world("site")
	wrow.info.Notifications = {}
	wrow.env.ExposedMembers.CivvisRivalsWarnings = function()
		return { { key = "missing_kind", kind = "NOTIFICATION_NONEXISTENT", title = "T", text = "B", x = 1, y = 1 } }
	end
	wrow:start(0)
	eq(wrow.players[0].properties.CivvisRivalsWarned1, nil, "missing notification must not mark warnedKey")
end

-- 6. CivvisHotseatHandicap.lua: nil DB in Gameplay, Deity++ split Firaxis seat,
--    and custom start era under CIVVIS_EXACT_OPENING.
do
	local bonusSrc = payload["CivvisBonuses.lua"]
	local function runBonuses(opts)
		local start = { GetX = function() return 21 end, GetY = function() return 18 end }
		local players = {}
		for id = 0, 3 do
			players[id] = {
				properties = {}, mods = {}, count = 2,
				GetID = function() return id end,
				IsMajor = function() return true end,
				IsAlive = function() return true end,
				IsHuman = function() return id == 0 end,
				GetProperty = function(s, k) return s.properties[k] end,
				SetProperty = function(s, k, v) s.properties[k] = v end,
				AttachModifierByID = function(s, m) s.mods[#s.mods + 1] = m; return true end,
				GetStartingPlot = function() return start end,
				GetCities = function() return { GetCapitalCity = function() return start end } end,
				GetUnits = function(s) return { GetCount = function() return s.count end } end,
			}
		end
		local activate, begin, built
		local diffs = opts.diffs or {}
		local env = {
			ipairs = ipairs, pairs = pairs, next = next, pcall = pcall, error = error, print = function() end,
			type = type, tonumber = tonumber, tostring = tostring, math = math, string = string, table = table,
			DB = nil, -- Civ VI Gameplay context has no DB global!
			Players = players,
			ExposedMembers = {},
			GlobalParameters = { CIVVIS_EXACT_OPENING = 1 },
			Game = { GetCurrentGameTurn = function() return 1 end, GetProperty = function() end },
			GameConfiguration = {
				IsAnyMultiplayer = function() return false end,
				GetValue = function(k) return opts.config[k] end,
				GetStartTurn = function() return 1 end,
				GetStartEra = function() return "START_ERA" end,
			},
			UnitManager = { InitUnitValidAdjacentHex = function(pid) players[pid].count = players[pid].count + 1 end },
			GameInfo = {
				Modifiers = setmetatable({}, { __index = function(_, id)
					if id:find("BOOSTS") then return nil end
					return (id:find("^CIVVIS_HANDICAP_") or id:find("^HIGH_DIFFICULTY_")) and true or nil
				end }),
				GlobalParameters = opts.globalParams or {},
				Eras = { START_ERA = { EraType = opts.era or "ERA_ANCIENT" } },
				Difficulties = setmetatable(opts.directDiffs or {}, {
					__call = function()
						local i = 0
						return function() i = i + 1; return diffs[i] end
					end,
				}),
			},
			PlayerConfigurations = setmetatable({}, { __index = function()
				return { GetHandicapTypeID = function() return opts.handicapHash end }
			end }),
			PlayerManager = {
				GetWasEverAliveMajors = function() return { players[0], players[1], players[2], players[3] } end,
			},
			GameEvents = {
				PlayerTurnStarted = { Add = function(fn) activate = fn end },
				CityBuilt = { Add = function(fn) built = fn end },
			},
			LuaEvents = { NewGameInitialized = { Add = function(fn) begin = fn end } },
		}
		local fn = assert(loadstring(bonusSrc, "CivvisBonuses.lua"))
		setfenv(fn, env)
		fn()
		if begin then begin() end
		for id = 0, 3 do if activate then activate(id) end end
		if built then for id = 0, 3 do built(id, 1, 21, 18) end end
		return players, env.ExposedMembers.CivvisHandicapReports
	end

	-- (a) DB == nil fallback scan + Deity++ custom difficulty (Index=8) in split game.
	local pDeityPlus = runBonuses({
		config = { CIVVIS_LINEUP = "split", CIVVIS_BONUSES = "ai8" },
		handicapHash = 8888,
		diffs = { { DifficultyType = "DIFFICULTY_DEITY_PLUS", Hash = 8888, Index = 8 } },
	})
	eq(#pDeityPlus[1].mods, 7, "CIVVIS seat 1 gets explicit ai8 modifiers under Deity++")
	eq(#pDeityPlus[2].mods, 7, "Firaxis seat 2 keeps stock HIGH_DIFFICULTY_* modifiers under Deity++")
	eq(pDeityPlus[2].mods[1], "HIGH_DIFFICULTY_SCIENCE_SCALING", "Firaxis seat 2 gets raw stock scaling")
	eq(pDeityPlus[2]:GetProperty("CivvisHandicapStockLevel"), 5, "Deity++ Index=8 maps to stock level 5")

	-- (b) Custom start era (ERA_PREHISTORIC) with CIVVIS_EXACT_OPENING=1:
	--     both CIVVIS and Firaxis keep modifiers, without double-spawning opening/city units.
	local pPrehist = runBonuses({
		config = { CIVVIS_LINEUP = "split", CIVVIS_BONUSES = "ai8" },
		era = "ERA_PREHISTORIC",
		handicapHash = 7777,
		directDiffs = { [7777] = { DifficultyType = "DIFFICULTY_DEITY", Hash = 7777, Index = 7 } },
	})
	eq(#pPrehist[1].mods, 7, "custom era CIVVIS ai8 still attaches modifiers")
	eq(#pPrehist[2].mods, 7, "custom era Firaxis stock still attaches modifiers")
	eq(pPrehist[1].count, 2, "custom era does not double-spawn opening/city units for CIVVIS")
	eq(pPrehist[2].count, 2, "custom era does not double-spawn opening/city units for Firaxis")

	-- (c) Custom start era with fair4 stamps difficulty receipt instead of refusing.
	local pFairPrehist = runBonuses({
		config = { CIVVIS_LINEUP = "split", CIVVIS_BONUSES = "fair4" },
		era = "ERA_PREHISTORIC",
		handicapHash = 7777,
		directDiffs = { [7777] = { DifficultyType = "DIFFICULTY_DEITY", Hash = 7777, Index = 7 } },
	})
	eq(pFairPrehist[1]:GetProperty("CivvisHandicapDifficulty"), 4, "custom era fair4 stamps difficulty receipt")
	eq(#pFairPrehist[1].mods, 0, "custom era fair4 keeps 0 bonuses for CIVVIS")
	eq(#pFairPrehist[2].mods, 7, "custom era fair4 restores stock bonuses for Firaxis")
end

print("workshop_r2_compat_test: ok")
