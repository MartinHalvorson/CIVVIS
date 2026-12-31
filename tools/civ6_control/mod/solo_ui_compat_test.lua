-- Run with Lua 5.1. Regression coverage for Single Player UI mod compatibility
-- (WASD/DMT/CQUI input release, AdditionalUserInterfaces hiding, 3D hex lens
-- guards, MPH/Restart pause menu guards, CQUI NotificationPanel load order,
-- and non-zero human seat / >12-civ scaling).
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
		count = function() return #list end,
	}
end

-- 1. UI-002, UI-003, UI-004, UI-006, SCALE-SEATS-01 on real CivvisSoloMark.lua
do
	local X = {}
	local localPlayer = 0
	local observer = 0
	local inputFn, frameFn, lensOnEvent
	local hudAlpha = 0.85
	local modPanelA = { alpha = 0.9, GetAlpha = function(s) return s.alpha end, SetAlpha = function(s, v) s.alpha = v end }
	local modPanelB = { alpha = 0.6, GetAlpha = function(s) return s.alpha end, SetAlpha = function(s, v) s.alpha = v end }
	local selfCtx
	local menuHidden = false
	local disabled = {}
	local detailsHidden = false
	local lensMap = {
		Yield_Icons = 10, City_Yields = 11,
		Hex_Coloring_Appeal_Level = 12,
		Hex_Coloring_Water_Availablity = 13,
		Cultural_Identity_Lens = 14,
		Power_Lens = 15,
	}
	local lensState = { [10] = true, [11] = false, [12] = true, [13] = false, [14] = true, [15] = false }
	local lensOn = makeEvent()
	local loaded = makeEvent()

	local env
	selfCtx = {
		alpha = 1.0,
		GetAlpha = function(s) return s.alpha end,
		SetAlpha = function(s, v) s.alpha = v end,
		SetUpdate = function(_, fn) frameFn = fn end,
		SetHide = function() end,
		SetShutdown = function() end,
		SetInputHandler = function(_, fn) inputFn = fn end,
		LookUpControl = function(_, path)
			if path == "/InGame/HUD" then
				return { GetAlpha = function() return hudAlpha end, SetAlpha = function(_, v) hudAlpha = v end }
			elseif path == "/InGame/AdditionalUserInterfaces" then
				return { GetChildren = function() return { selfCtx, modPanelA, modPanelB } end }
			elseif path == "/InGame/TopOptionsMenu" then
				return { IsHidden = function() return menuHidden end }
			elseif path == "/InGame/TopOptionsMenu/DetailsBox" then
				return { IsHidden = function() return detailsHidden end, SetHide = function(_, h) detailsHidden = h end }
			elseif path:match("^/InGame/TopOptionsMenu/(.+)$") then
				local btn = path:match("^/InGame/TopOptionsMenu/(.+)$")
				return { SetDisabled = function(_, d) disabled[btn] = d end, IsDisabled = function() return disabled[btn] == true end }
			end
			return nil
		end,
	}

	local slotStatus = {}
	local majors = {}
	local function mkPlayer(id)
		return {
			GetID = function() return id end,
			IsAlive = function() return true end,
			IsTurnActive = function() return id == localPlayer end,
			IsHuman = function() return slotStatus[id] == 1 end,
		}
	end

	env = setmetatable({
		ExposedMembers = X,
		CivvisControlConfig = { RequireHarness = true, SoloSeats = { 1, 2, 3 }, RunTag = "ui-test" },
		CivvisSoloLive = function() return true end,
		CivvisSoloLineup = function() return "mixed" end,
		ContextPtr = selfCtx,
		Controls = { TurnWait = { SetHide = function() end }, Notice = { SetHide = function() end }, NoticeText = { SetText = function() end } },
		Keys = { VK_ESCAPE = 27 },
		KeyEvents = { KeyDown = 1, KeyUp = 2 },
		MouseEvents = { LButtonDown = 10, LButtonUp = 11, RButtonUp = 12, MButtonUp = 13, PointerUp = 14 },
		SlotStatus = { SS_TAKEN = 1, SS_COMPUTER = 2 },
		InputContext = { World = 1, Loading = 2 },
		Input = { GetActiveContext = function() return 1 end, PushActiveContext = function() end, PopContext = function() end },
		Game = {
			GetLocalPlayer = function() return localPlayer end,
			GetLocalObserver = function() return observer end,
			GetCurrentGameTurn = function() return 10 end,
			GetMaxGameTurns = function() return 300 end,
			IsVictoryEnabled = function() return true end,
		},
		GameConfiguration = {
			IsAnyMultiplayer = function() return false end,
			GetValue = function() return nil end,
		},
		Players = setmetatable({}, { __index = function(_, id) return majors[id] end }),
		PlayerConfigurations = setmetatable({}, {
			__index = function(_, id)
				return {
					GetSlotStatus = function() return slotStatus[id] or 2 end,
					SetSlotStatus = function(_, s) slotStatus[id] = s end,
					GetCivilizationTypeName = function() return "CIVILIZATION_ROME" end,
					GetLeaderTypeName = function() return "LEADER_TRAJAN" end,
					GetCivilizationShortDescription = function() return "Rome" end,
				}
			end,
		}),
		PlayerManager = {
			GetWasEverAliveMajors = function()
				local out = {}
				for _, p in pairs(majors) do out[#out + 1] = p end
				return out
			end,
			GetAliveMajorIDs = function()
				local out = {}
				for id in pairs(majors) do out[#out + 1] = id end
				table.sort(out)
				return out
			end,
		},
		Network = { BroadcastPlayerInfo = function() end },
		DiplomacyManager = { FindOpenSessionID = function() return nil end },
		DealManager = { HasPendingDeal = function() return false end },
		UI = {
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
			IsLayerOn = function(layer) return lensState[layer] == true end,
			ToggleLayerOff = function(layer) lensState[layer] = false end,
			ToggleLayerOn = function(layer) lensState[layer] = true; lensOn.fire(layer) end,
		},
		Options = {
			GetAudioOption = function() return 0 end,
			SetAudioOption = function() end,
		},
		Automation = { GetTime = function() return 1 end, Log = function() end },
		Events = {
			Camera_Updated = makeEvent(),
			LensLayerOn = lensOn,
			UnitMoveComplete = makeEvent(),
			CombatVisBegin = makeEvent(),
			CombatVisEnd = makeEvent(),
			DiplomacyDealEnacted = makeEvent(),
			DiplomacySessionClosed = makeEvent(),
			DiplomacyStatement = makeEvent(),
			LocalPlayerTurnEnd = makeEvent(),
			LocalPlayerTurnBegin = makeEvent(),
			LoadGameViewStateDone = loaded,
			LoadScreenClose = makeEvent(),
			PlayerDefeat = makeEvent(),
			PlayerRestored = makeEvent(),
		},
		LuaEvents = { CivvisControlPeek = function() end, CivvisControlPulse = function() end },
		GameInfo = {
			ExcludedGreatPersonClasses = function() return function() return nil end end,
			LeaderTraits = function() return function() return nil end end,
			CivilizationTraits = function() return function() return nil end end,
		},
	}, { __index = _G })

	local chunk = assert(loadfile(here .. "/CivvisSoloMark.lua"))
	setfenv(chunk, env)
	chunk()

	-- SCALE-SEATS-01: human at seat 2 (non-zero!) with AI at seat 0, 1, 3, 12
	localPlayer, observer = 2, 2
	for _, id in ipairs({ 0, 1, 2, 3, 12 }) do
		majors[id] = mkPlayer(id)
		slotStatus[id] = (id == 2) and 1 or 2
	end
	loaded.fire()
	check("non-zero human: seat 0 excluded from CivvisSoloSeats", X.CivvisSoloSeats[0], nil)
	check("non-zero human: seat 1 included in CivvisSoloSeats", X.CivvisSoloSeats[1], true)
	check("non-zero human: seat 3 included in CivvisSoloSeats", X.CivvisSoloSeats[3], true)
	check("non-zero human: seat 12 excluded (>11) from CivvisSoloSeats", X.CivvisSoloSeats[12], nil)
	check("non-zero human: seat 0 and 12 routed to CivvisAiFixRest",
		X.CivvisAiFixRest:find(",0,", 1, true) ~= nil and X.CivvisAiFixRest:find(",12,", 1, true) ~= nil, true)

	-- Begin a rival handoff (open.seat = 1, open.person = 2)
	localPlayer = 1
	X.CivvisSoloOpen = { seat = 1, person = 2, turn = 10, close = "agent", borrowed = false }
	X.CivvisSoloAfter = function() return nil end
	frameFn(0.6) -- marks next (none)
	frameFn(0.2) -- calls press -> beginView -> protect -> guardMenu

	-- UI-003: AdditionalUserInterfaces sibling mod panels hidden while selfCtx stays visible
	check("HUD hidden during handoff", hudAlpha, 0)
	check("AdditionalUserInterfaces mod panel A hidden", modPanelA.alpha, 0)
	check("AdditionalUserInterfaces mod panel B hidden", modPanelB.alpha, 0)
	check("CivvisSoloMark self context stays visible", selfCtx.alpha, 1.0)

	-- UI-004: 3D hex lenses (More Lenses Appeal + Loyalty) turned off and kept off during handoff
	check("Yield_Icons hidden during handoff", lensState[10], false)
	check("Hex_Coloring_Appeal_Level (More Lenses) hidden during handoff", lensState[12], false)
	check("Cultural_Identity_Lens hidden during handoff", lensState[14], false)
	-- Simulate More Lenses trying to re-enable Hex_Coloring_Appeal_Level mid-handoff
	env.UILens.ToggleLayerOn(12)
	check("More Lenses re-enabling Appeal layer during handoff is immediately suppressed", lensState[12], false)
	-- Simulate Settler lens trying to activate during handoff (was originally off)
	env.UILens.ToggleLayerOn(13)
	check("Settler lens activating during handoff is immediately suppressed", lensState[13], false)

	-- UI-006: guardMenu disables MPH HelperButton and Turn-1 RestartButton
	frameFn(0.05)
	check("guardMenu disables HelperButton (MPH)", disabled.HelperButton, true)
	check("guardMenu disables RestartButton", disabled.RestartButton, true)
	check("guardMenu still disables QuickSaveButton", disabled.QuickSaveButton, true)

	-- UI-002: Input handler blocks KeyDown/LButtonDown but passes through KeyUp/Mouse*Up/Escape
	check("KeyDown blocked during handoff", inputFn(1, 87), true)
	check("LButtonDown blocked during handoff", inputFn(10, 0), true)
	check("KeyUp passes through (WASD/DMT/CQUI never stick)", inputFn(2, 87), false)
	check("LButtonUp passes through", inputFn(11, 0), false)
	check("RButtonUp passes through", inputFn(12, 0), false)
	check("MButtonUp passes through", inputFn(13, 0), false)
	check("PointerUp passes through", inputFn(14, 0), false)
	check("Escape still passes through", inputFn(1, 27), false)

	-- End handoff: human returns to local player -> mod panels & originally-on lenses restored, originally-off lenses stay off
	localPlayer = 2
	X.CivvisSoloOpen = nil
	frameFn(0.05)
	check("HUD alpha restored after handoff", hudAlpha, 0.85)
	check("AdditionalUserInterfaces mod panel A alpha restored", modPanelA.alpha, 0.9)
	check("AdditionalUserInterfaces mod panel B alpha restored", modPanelB.alpha, 0.6)
	check("Yield_Icons restored after handoff", lensState[10], true)
	check("Hex_Coloring_Appeal_Level restored after handoff", lensState[12], true)
	check("Cultural_Identity_Lens restored after handoff", lensState[14], true)
	check("Hex_Coloring_Water_Availablity stays off (was off before handoff)", lensState[13], false)
	check("Power_Lens stays off (was off before handoff)", lensState[15], false)

	-- UI-007: the pause menu stays open from one player's turn into another's. Civ VI sets these four itself
	-- then (InGameTopOptionsMenu.lua:734 `Events.PlayerTurnActivated.Add( EventRefreshButtons )`, :336
	-- `Controls.SaveGameButton:SetDisabled( not bCanSave )`): on for an active local player, a marked rival
	-- too, and off while others play. Restart and Multiplayer Helper's button it never sets.
	local GAMES, LEFT = { "QuickSaveButton", "SaveGameButton", "LoadGameButton", "RetireButton" }, { "RestartButton", "HelperButton" }
	local function refresh(active) for _, name in ipairs(GAMES) do disabled[name] = not active end end
	local function handoff(before, after, what)
		for _, name in ipairs(LEFT) do disabled[name] = false end
		refresh(before)
		localPlayer = 1
		X.CivvisSoloOpen = { seat = 1, person = 2, turn = 11, close = "agent", borrowed = false }
		frameFn(0.6); frameFn(0.2); frameFn(0.05)
		for _, name in ipairs(GAMES) do check(name .. " is off during the handoff", disabled[name], true) end
		for _, name in ipairs(LEFT) do check(name .. " is off during the handoff", disabled[name], true) end
		localPlayer = 2
		refresh(after)
		X.CivvisSoloOpen = nil
		frameFn(0.05)
		for _, name in ipairs(GAMES) do check(name .. what, disabled[name], not after) end
		for _, name in ipairs(LEFT) do check(name .. " is back after the handoff", disabled[name], false) end
	end
	handoff(true, false, " stays off while the next opponent plays")
	handoff(false, true, " stays on in the person's own turn")
end

-- 2. UI-005 / CMX-009: NotificationPanel_Civvis + CQUI in BOTH include orders
local function testNotificationOrder(order)
	local baseAddedCalls, baseChangedCalls, cquiCultureBombCalls = 0, 0, 0
	local notifAddedEv = makeEvent()
	local localChangedEv = makeEvent()
	local X = { CivvisSoloViewer = 0 }
	local curPlayer = 0

	local env = setmetatable({
		ExposedMembers = X,
		Game = { GetLocalPlayer = function() return curPlayer end },
		Events = {
			NotificationAdded = notifAddedEv,
			LocalPlayerChanged = localChangedEv,
		},
		ClearNotifications = function() end,
	}, { __index = _G })

	-- Base NotificationPanel.lua functions
	env.OnNotificationAdded = function(pid, nid) baseAddedCalls = baseAddedCalls + 1 end
	env.OnLocalPlayerChanged = function() baseChangedCalls = baseChangedCalls + 1 end
	env.LateInitialize = function()
		env.Events.NotificationAdded.Add(env.OnNotificationAdded)
		env.Events.LocalPlayerChanged.Add(env.OnLocalPlayerChanged)
	end

	local function loadCivvis()
		local chunk = assert(loadfile(here .. "/NotificationPanel_Civvis.lua"))
		setfenv(chunk, env)
		chunk()
	end
	local function loadCqui()
		-- Exact pattern of CQUI NotificationPanel_CQUI.lua:9-10,102-120,317-329
		local BASE_CQUI_OnNotificationAdded = env.OnNotificationAdded
		local BASE_CQUI_LateInitialize = env.LateInitialize
		env.OnNotificationAdded = function(pid, nid)
			if pid == env.Game.GetLocalPlayer() then
				cquiCultureBombCalls = cquiCultureBombCalls + 1
			end
			BASE_CQUI_OnNotificationAdded(pid, nid)
		end
		env.LateInitialize = function()
			BASE_CQUI_LateInitialize()
			env.Events.NotificationAdded.Remove(BASE_CQUI_OnNotificationAdded)
			env.Events.NotificationAdded.Add(env.OnNotificationAdded)
		end
	end

	if order == "Civvis_then_CQUI" then
		loadCivvis(); loadCqui()
	else
		loadCqui(); loadCivvis()
	end
	env.LateInitialize()

	-- During rival handoff (viewer=0, localPlayer=1): neither CQUI nor Base may run for rival
	curPlayer = 1
	notifAddedEv.fire(1, 500)
	localChangedEv.fire()
	check(order .. ": CQUI culture-bomb hook blocked for rival", cquiCultureBombCalls, 0)
	check(order .. ": Base OnNotificationAdded blocked for rival", baseAddedCalls, 0)
	check(order .. ": Base OnLocalPlayerChanged blocked for rival", baseChangedCalls, 0)

	-- During human turn (viewer=0, localPlayer=0): both CQUI and Base run normally
	curPlayer = 0
	notifAddedEv.fire(0, 501)
	localChangedEv.fire()
	check(order .. ": CQUI hook runs for human", cquiCultureBombCalls > 0, true)
	check(order .. ": Base OnNotificationAdded runs for human", baseAddedCalls > 0, true)
	check(order .. ": Base OnLocalPlayerChanged runs for human", baseChangedCalls, 1)
end

testNotificationOrder("Civvis_then_CQUI")
testNotificationOrder("CQUI_then_Civvis")

print(string.format("%d checks, %d failures", checks, failures))
os.exit(failures == 0 and 0 or 1)
