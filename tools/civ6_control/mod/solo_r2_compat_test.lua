-- Round 2 compatibility regressions for Single Player UI hooks, modal lenses,
-- GC wraparound, Diplomacy pacts, Corporations, and BBG victory detection.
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

local function makeEvent()
	local list = {}
	return {
		Add = function(fn) list[#list + 1] = fn end,
		Remove = function(fn)
			for i = #list, 1, -1 do
				if list[i] == fn then table.remove(list, i) end
			end
		end,
		fire = function(...)
			for _, fn in ipairs(list) do fn(...) end
		end,
	}
end

-- 1. SPUI-2 & SOLO-VICT-01: CivvisSoloMark.lua modal lens teardown + BBG victory open list
do
	local X = {}
	local localPlayer, observer = 0, 0
	local frameFn
	local activeLens = "Religion"
	local interfaceMode = 2 -- VIEW_MODAL_LENS
	local lensMap = {
		Yield_Icons = 10, City_Yields = 11,
		Hex_Coloring_Appeal_Level = 12,
		Hex_Coloring_Religion = 16,
		Hex_Coloring_Continent = 17,
	}
	local lensState = { [10] = true, [11] = false, [12] = true, [16] = true, [17] = false }
	local lensOn = makeEvent()
	local loaded = makeEvent()
	local logs = {}
	local victoryCalls = {}
	local slotStatus = { [0] = 1, [1] = 2 }
	local majors = {}
	for id = 0, 1 do
		majors[id] = {
			GetID = function() return id end,
			IsAlive = function() return true end,
			IsTurnActive = function() return id == localPlayer end,
			IsHuman = function() return slotStatus[id] == 1 end,
		}
	end
	local selfCtx = {
		alpha = 1.0,
		GetAlpha = function(s) return s.alpha end,
		SetAlpha = function(s, v) s.alpha = v end,
		SetUpdate = function(_, fn) frameFn = fn end,
		SetHide = function() end, SetShutdown = function() end, SetInputHandler = function() end,
		LookUpControl = function() return nil end,
	}
	local env = setmetatable({
		ExposedMembers = X,
		CivvisControlConfig = { RequireHarness = true, SoloSeats = { 1 }, RunTag = "r2-ui" },
		CivvisSoloLive = function() return true end,
		CivvisSoloLineup = function() return "mixed" end,
		ContextPtr = selfCtx,
		Controls = { TurnWait = { SetHide = function() end }, Notice = { SetHide = function() end }, NoticeText = { SetText = function() end } },
		Keys = { VK_ESCAPE = 27 }, KeyEvents = { KeyDown = 1, KeyUp = 2 },
		MouseEvents = { LButtonDown = 10, LButtonUp = 11, RButtonUp = 12, MButtonUp = 13, PointerUp = 14 },
		SlotStatus = { SS_TAKEN = 1, SS_COMPUTER = 2 },
		InputContext = { World = 1, Loading = 2 },
		Input = { GetActiveContext = function() return 1 end, PushActiveContext = function() end, PopContext = function() end },
		InterfaceModeTypes = { SELECTION = 1, VIEW_MODAL_LENS = 2 },
		Game = {
			GetLocalPlayer = function() return localPlayer end,
			GetLocalObserver = function() return observer end,
			GetCurrentGameTurn = function() return 10 end,
			GetMaxGameTurns = function() return 300 end,
			IsVictoryEnabled = function(key)
				victoryCalls[key] = true
				if key == "VICTORY_CONQUEST" then return false end
				return key == "VICTORY_TECHNOLOGY" or key == "VICTORY_TRADITIONAL_DOMINATION"
			end,
		},
		GameConfiguration = { IsAnyMultiplayer = function() return false end, GetValue = function() return nil end },
		Players = setmetatable({}, { __index = function(_, id) return majors[id] end }),
		PlayerConfigurations = setmetatable({}, { __index = function(_, id)
			return {
				GetSlotStatus = function() return slotStatus[id] or 2 end,
				SetSlotStatus = function(_, s) slotStatus[id] = s end,
				GetCivilizationTypeName = function() return "CIVILIZATION_ROME" end,
				GetLeaderTypeName = function() return "LEADER_TRAJAN" end,
				GetCivilizationShortDescription = function() return "Rome" end,
			}
		end }),
		PlayerManager = {
			GetWasEverAliveMajors = function() return { majors[0], majors[1] } end,
			GetAliveMajorIDs = function() return { 0, 1 } end,
		},
		Network = { BroadcastPlayerInfo = function() end },
		DiplomacyManager = { FindOpenSessionID = function() return nil end },
		DealManager = { HasPendingDeal = function() return false end },
		UI = {
			GetInterfaceMode = function() return interfaceMode end,
			GetHeadSelectedCity = function() return nil end,
			GetHeadSelectedUnit = function() return nil end,
			GetMapLookAtWorldTarget = function() return 0, 0 end,
			GetMapZoom = function() return 0.5 end,
			GetPlotCoordFromWorld = function() return 5, 5 end,
			LookAtPlot = function() end,
			IsProcessingMessages = function() return false end,
			IsGameCoreBusy = function() return false end,
			HasSentTurnComplete = function() return false end,
			RequestPlayerOperation = function() end,
			RequestAction = function() end,
		},
		PlayerOperations = { EXECUTE_SCRIPT = 1 },
		ActionTypes = { ACTION_ENDTURN = 1 },
		UILens = {
			CreateLensLayerHash = function(name) return lensMap[name] end,
			IsLensActive = function(name) return activeLens == name end,
			IsLayerOn = function(layer) return lensState[layer] == true end,
			ToggleLayerOff = function(layer) lensState[layer] = false end,
			ToggleLayerOn = function(layer) lensState[layer] = true; lensOn.fire(layer) end,
		},
		Options = { GetAudioOption = function() return 0 end, SetAudioOption = function() end },
		Automation = { GetTime = function() return 1 end, Log = function(line) logs[#logs + 1] = line end },
		Events = {
			Camera_Updated = makeEvent(), LensLayerOn = lensOn,
			UnitMoveComplete = makeEvent(), CombatVisBegin = makeEvent(), CombatVisEnd = makeEvent(),
			DiplomacyDealEnacted = makeEvent(), DiplomacySessionClosed = makeEvent(), DiplomacyStatement = makeEvent(),
			LocalPlayerTurnEnd = makeEvent(), LocalPlayerTurnBegin = makeEvent(),
			LoadGameViewStateDone = loaded, LoadScreenClose = makeEvent(),
			PlayerDefeat = makeEvent(), PlayerRestored = makeEvent(),
		},
		LuaEvents = { CivvisControlPeek = function() end, CivvisControlPulse = function() end },
		GameInfo = {
			Victories = {
				VICTORY_TECHNOLOGY = { VictoryType = "VICTORY_TECHNOLOGY" },
				VICTORY_CONQUEST = { VictoryType = "VICTORY_CONQUEST" },
				VICTORY_TRADITIONAL_DOMINATION = { VictoryType = "VICTORY_TRADITIONAL_DOMINATION" },
				-- VICTORY_RELIGIOUS / CULTURE / DIPLOMATIC omitted to simulate deleted victory rows
			},
			ExcludedGreatPersonClasses = function() return function() end end,
			LeaderTraits = function() return function() end end,
			CivilizationTraits = function() return function() end end,
		},
	}, { __index = _G })

	local chunk = assert(loadfile(here .. "/CivvisSoloMark.lua"))
	setfenv(chunk, env)
	chunk()
	loaded.fire()

	-- SOLO-VICT-01: BBG VICTORY_TRADITIONAL_DOMINATION enables "conquest"; deleted rows not queried.
	local soloGameLog = table.concat(logs, "\n")
	check("SOLO-VICT-01: solo_game includes conquest via VICTORY_TRADITIONAL_DOMINATION",
		soloGameLog:find('"open":%["technology","conquest"%]') ~= nil, true)
	check("SOLO-VICT-01: deleted VICTORY_RELIGIOUS never queried", victoryCalls.VICTORY_RELIGIOUS, nil)

	-- SPUI-2: Human opens modal Religion/Appeal lens (VIEW_MODAL_LENS). Handoff starts.
	localPlayer = 1
	X.CivvisSoloOpen = { seat = 1, person = 0, turn = 10, close = "agent", borrowed = false }
	X.CivvisSoloAfter = function() return nil end
	frameFn(0.6)
	frameFn(0.2)
	check("SPUI-2: Religion layer turned off during handoff", lensState[16], false)
	check("SPUI-2: Appeal layer turned off during handoff", lensState[12], false)
	check("SPUI-2: Yield_Icons turned off during handoff", lensState[10], false)

	-- SelectedUnit.OnLocalPlayerChanged exits VIEW_MODAL_LENS into Default/SELECTION.
	activeLens = "Default"
	interfaceMode = 1

	-- Return to human: modal lenses must NOT be orphaned ON in SELECTION mode; Yield_Icons MUST restore.
	localPlayer = 0
	X.CivvisSoloOpen = nil
	frameFn(0.05)
	check("SPUI-2: Yield_Icons restored after handoff", lensState[10], true)
	check("SPUI-2: Religion modal layer NOT re-enabled into SELECTION", lensState[16], false)
	check("SPUI-2: Appeal modal layer NOT re-enabled into SELECTION", lensState[12], false)

	-- Default-lens overlay (active under Default/SELECTION, e.g. CQUI hover): MUST still restore.
	lensState[12] = true
	localPlayer = 1
	X.CivvisSoloOpen = { seat = 1, person = 0, turn = 11, close = "agent", borrowed = false }
	frameFn(0.6)
	frameFn(0.2)
	check("SPUI-2: Default-lens overlay hidden during handoff", lensState[12], false)
	localPlayer = 0
	X.CivvisSoloOpen = nil
	frameFn(0.05)
	check("SPUI-2: Default-lens overlay restored after handoff", lensState[12], true)
end

-- 2. SPUI-4 & SPUI-5: ToolTipLoader_CivvisMap.lua consecutive Sukritact hovers + CQUI CityBannerManager
do
	local function runMapHook(panelName, extraGlobals)
		local cityYieldsOn = false
		local headCity = nil
		local playingEv = makeEvent()
		local rawLens = {
			CreateLensLayerHash = function(name) return name == "City_Yields" and 99 or 1 end,
			IsLayerOn = function(layer) return layer == 99 and cityYieldsOn end,
			SetLayerHexesArea = function() end,
			ToggleLayerOn = function(layer) if layer == 99 then cityYieldsOn = true end end,
			ToggleLayerOff = function(layer) if layer == 99 then cityYieldsOn = false end end,
			ClearLayerHexes = function() end,
		}
		local env = setmetatable({
			ContextPtr = { GetID = function() return panelName end },
			ExposedMembers = { CivvisSoloMark = 1 },
			Game = { GetLocalPlayer = function() return 0 end, GetLocalObserver = function() return 0 end },
			UI = {
				GetHeadSelectedCity = function() return headCity end,
				GetInterfaceMode = function() return 1 end,
			},
			InterfaceModeTypes = { SELECTION = 1, MAKE_TRADE_ROUTE = 2 },
			UILens = rawLens,
			LuaEvents = { CivvisSoloPlaying = playingEv },
		}, { __index = _G })
		for k, v in pairs(extraGlobals or {}) do env[k] = v end
		local chunk = assert(loadfile(here .. "/ToolTipLoader_CivvisMap.lua"))
		setfenv(chunk, env)
		chunk()
		playingEv.fire()
		return env, function() return cityYieldsOn end, function(c) headCity = c end, function(v) cityYieldsOn = v end
	end

	-- SPUI-5: Consecutive Sukritact PlotInfo_Citizens hovers without intermediate HideCitizens.
	local sukEnv, isOn = runMapHook("PlotInfo_Citizens", {
		ShowCitizens = function() end, HideCitizens = function() end,
	})
	sukEnv.UILens.SetLayerHexesArea(99, 0, {})
	sukEnv.UILens.ToggleLayerOn(99)
	check("SPUI-5: City_Yields ON during first hover", isOn(), true)
	sukEnv.UILens.SetLayerHexesArea(99, 0, {})
	sukEnv.UILens.ToggleLayerOn(99)
	check("SPUI-5: City_Yields ON during second consecutive hover", isOn(), true)
	sukEnv.UILens.ClearLayerHexes(99)
	check("SPUI-5: City_Yields turned OFF after HideCitizens following consecutive hovers", isOn(), false)

	-- SPUI-4: CQUI CityBannerManager hover turns City_Yields OFF on exit, respects already-ON & city view.
	local cquiEnv, cquiOn, setCity, setLayer = runMapHook("CityBannerManager", {
		CQUI_OnBannerMouseEnter = function() end, CQUI_OnBannerMouseExit = function() end,
	})
	cquiEnv.UILens.SetLayerHexesArea(99, 0, {})
	cquiEnv.UILens.ToggleLayerOn(99)
	check("SPUI-4: CQUI hover turns City_Yields ON", cquiOn(), true)
	cquiEnv.UILens.ClearLayerHexes(99)
	check("SPUI-4: CQUI banner mouse-exit turns City_Yields OFF", cquiOn(), false)
	-- Already ON before hover (Map Yields ON): must stay ON after exit.
	setLayer(true)
	cquiEnv.UILens.SetLayerHexesArea(99, 0, {})
	cquiEnv.UILens.ToggleLayerOn(99)
	cquiEnv.UILens.ClearLayerHexes(99)
	check("SPUI-4: pre-existing Map Yields ON preserved after CQUI banner hover", cquiOn(), true)
	-- City view selected: must not turn City_Yields OFF.
	setLayer(false)
	setCity({})
	cquiEnv.UILens.SetLayerHexesArea(99, 0, {})
	cquiEnv.UILens.ToggleLayerOn(99)
	cquiEnv.UILens.ClearLayerHexes(99)
	check("SPUI-4: city view City_Yields preserved", cquiOn(), true)
end

-- 3. SOLO-GC-001, SOLO-PACT-001, SOLO-CORP-001: CivvisSolo.lua & CivvisSoloSeat.lua
do
	local heapKb = -1800000 -- 2.29 GiB reload in negative 32-bit collectgarbage("count") band
	local steps, collects = 0, 0
	local alliedCalls = {}
	local pactHandler, settleHandler
	local X = {}
	local moddedMerchant = {
		props = {},
		GetType = function() return 10 end,
		GetGreatPerson = function() return { GetIndividual = function() return 43 end } end,
		SetProperty = function(s, k, v) s.props[k] = v end,
	}
	local env = setmetatable({
		ExposedMembers = X,
		collectgarbage = function(what, size)
			if what == "count" then return heapKb end
			if what == "step" then steps = steps + 1; return true end
			if what == "collect" then collects = collects + 1; heapKb = heapKb - 64 * 1024; return 0 end
		end,
		Game = { GetCurrentGameTurn = function() return 100 end, GetLocalPlayer = function() return 0 end },
		GameConfiguration = { IsAnyMultiplayer = function() return false end, GetStartTurn = function() return 1 end },
		SlotStatus = { SS_TAKEN = 1, SS_COMPUTER = 2 },
		PlayerConfigurations = setmetatable({}, { __index = function()
			return { GetSlotStatus = function() return 2 end, SetSlotStatus = function() end }
		end }),
		PlayerManager = { SetLocalPlayerAndObserver = function() end, GetAliveMajorIDs = function() return { 0, 1, 2 } end },
		UnitManager = { FinishMoves = function() end },
		GameInfo = {
			-- Base Game: Alliances table absent (nil). Units maps 10 to non-UNIT_GREAT_MERCHANT.
			Alliances = nil,
			Units = { [10] = { UnitType = "UNIT_TRADER" } },
		},
		Players = {
			[1] = {
				IsHuman = function() return false end,
				IsTurnActive = function() return true end,
				GetDiplomacy = function()
					return {
						HasMet = function() return true end,
						IsAtWarWith = function() return false end,
						SetHasDeclaredFriendship = function(_, to, val) alliedCalls[#alliedCalls + 1] = { "friend", to, val } end,
						SetHasAllied = function(_, to, val) alliedCalls[#alliedCalls + 1] = { "ally", to, val } end,
					}
				end,
				GetUnits = function() return { Members = function() return ipairs({ moddedMerchant }) end } end,
			},
		},
		GameEvents = setmetatable({
			CivvisSoloPact = { Add = function(fn) pactHandler = fn end },
			CivvisSoloSettle = { Add = function(fn) settleHandler = fn end },
		}, { __index = function() return { Add = function() end } end }),
		Events = setmetatable({}, { __index = function() return { Add = function() end } end }),
		LuaEvents = setmetatable({}, { __index = function() return { Add = function() end } end }),
	}, { __index = _G })

	local chunk = assert(loadfile(here .. "/CivvisSolo.lua"))
	setfenv(chunk, env)
	chunk()

	-- SOLO-GC-001 (a): Reload at -1,800,000 KB (~2.29 GiB) + 80 MiB growth MUST trigger collect/sweep!
	X.CivvisSoloMark = function() end
	X.CivvisSoloOpen = { seat = 1, person = 0, turn = 100, close = "agent" }
	heapKb = -1800000 + 80 * 1024
	X.CivvisSoloRelease()
	check("SOLO-GC-001: reload at >2 GiB triggers collect after +80 MiB", collects, 1)

	-- SOLO-GC-001 (b): Large >64 MiB heap shrink re-anchors baseline so subsequent +80 MiB collects!
	heapKb = heapKb - 200 * 1024
	X.CivvisSoloOpen = { seat = 1, person = 0, turn = 101, close = "agent" }
	X.CivvisSoloRelease()
	check("SOLO-GC-001: large shrink does not immediately collect", collects, 1)
	heapKb = heapKb + 80 * 1024
	X.CivvisSoloOpen = { seat = 1, person = 0, turn = 102, close = "agent" }
	X.CivvisSoloRelease()
	check("SOLO-GC-001: +80 MiB after large shrink triggers collect", collects, 2)

	-- SOLO-PACT-001: Base Game (Alliances == nil) + MPH deleted alliance row + nil order.
	pactHandler(1, nil)
	pactHandler(1, { Target = 2, Alliance = "ALLIANCE_RESEARCH" }) -- Base Game: ignored safely
	check("SOLO-PACT-001: Base Game ignores XP1/XP2 alliance kind without crash", #alliedCalls, 0)
	pactHandler(1, { Target = 2, Alliance = "ALLIANCE" }) -- Base Game boolean alliance
	check("SOLO-PACT-001: Base Game ALLIANCE passes boolean true", alliedCalls[1] and alliedCalls[1][3], true)
	env.GameInfo.Alliances = { ALLIANCE_MILITARY = { Index = 2 } } -- ALLIANCE_RESEARCH deleted by MPH
	pactHandler(1, { Target = 2, Alliance = "ALLIANCE_RESEARCH" })
	check("SOLO-PACT-001: MPH deleted ALLIANCE_RESEARCH skipped without crash", #alliedCalls, 1)
	pactHandler(1, { Target = 2, Alliance = "ALLIANCE_MILITARY" })
	check("SOLO-PACT-001: present ALLIANCE_MILITARY passes Index 2", alliedCalls[2] and alliedCalls[2][3], 2)

	-- SOLO-CORP-001: Non-UNIT_GREAT_MERCHANT unique/modded Great Merchant keeps corporation reservation.
	X.CivvisSoloOpen = { seat = 1, person = 0, turn = 103, quiet = "asked", corporations = { [43] = "site_43" } }
	settleHandler(1)
	check("SOLO-CORP-001: unique/modded Great Merchant keeps CivvisCorporation1", moddedMerchant.props.CivvisCorporation1, "site_43")
end

-- 4. SOLO-PACT-001 in CivvisSoloSeat.lua: missing DiplomaticActions / Alliances & throwing IsDiplomaticActionValid
do
	local ops = 0
	local X = { CivvisSoloWelcome = { [2] = { turn = 50, from = { [1] = true } } } }
	local env = setmetatable({
		ExposedMembers = X,
		CivvisControlConfig = { SoloSeat = true, HotseatSeat = 1 },
		DiplomacyManager = {}, DealManager = {},
		Game = { GetCurrentGameTurn = function() return 50 end, GetLocalPlayer = function() return 1 end },
		GameConfiguration = { GetGameSpeedType = function() return 1 end },
		GameInfo = {
			GameSpeeds = { [1] = { CostMultiplier = 100 } },
			DiplomaticStates = { [1] = { StateType = "DIPLO_STATE_FRIENDLY" } },
			DiplomaticActions = {}, -- MPH deleted DIPLOACTION_DECLARE_FRIENDSHIP & DIPLOACTION_ALLIANCE_RESEARCH
			Alliances = {},
		},
		Players = {
			[1] = {
				GetDiplomacy = function()
					return {
						GetMetTurn = function() return 10 end,
						GetDeclaredFriendshipTurn = function() return -1 end,
						IsAtWarWith = function() return false end,
						IsDiplomaticActionValid = function() error("host refused unknown diplo action") end,
					}
				end,
				GetDiplomaticAI = function() return { GetDiplomaticStateIndex = function() return 1 end } end,
			},
		},
		PlayerOperations = { EXECUTE_SCRIPT = 1 },
		UI = { RequestPlayerOperation = function() ops = ops + 1 end },
		Events = setmetatable({}, { __index = function() return { Add = function() end } end }),
		LuaEvents = setmetatable({}, { __index = function() return { Add = function() end } end }),
		ContextPtr = { SetUpdate = function() end, SetShutdown = function() end },
	}, { __index = _G })
	local chunk = assert(loadfile(here .. "/CivvisSoloSeat.lua"))
	setfenv(chunk, env)
	chunk()
	local okPact, reasonPact = env.CivvisSolo.pact(2, "ALLIANCE_RESEARCH")
	check("SOLO-PACT-001: pact short-circuits missing action/alliance", okPact, false)
	check("SOLO-PACT-001: pact reason", reasonPact, "pact_not_offered")
	local okBef, reasonBef = env.CivvisSolo.befriend(2)
	check("SOLO-PACT-001: befriend short-circuits missing action", okBef, false)
	check("SOLO-PACT-001: befriend reason", reasonBef, "friendship_not_offered")
	-- Even if DiplomaticActions table contains the key, a throwing IsDiplomaticActionValid is caught.
	env.GameInfo.DiplomaticActions = { DIPLOACTION_DECLARE_FRIENDSHIP = { Index = 1 } }
	local okThrow, reasonThrow = env.CivvisSolo.befriend(2)
	check("SOLO-PACT-001: befriend catches throwing IsDiplomaticActionValid", okThrow, false)
	check("SOLO-PACT-001: befriend throw reason", reasonThrow, "friendship_not_offered")
	check("SOLO-PACT-001: zero ops sent on invalid actions", ops, 0)
end

print(string.format("solo_r2_compat_test: %d checks, %d failures", checks, failures))
os.exit(failures == 0 and 0 or 1)
