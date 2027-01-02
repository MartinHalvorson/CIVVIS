-- A computer rival's seat played by CIVVIS in Single Player: the turn is opened
-- for it, its agent is pointed at the seat, and the turn is closed (CivvisSolo.lua,
-- CivvisSoloMark.lua, CivvisSoloSeat.lua), run together here on a small fake game.
--
-- Run: lua5.1 tools/civ6_control/mod/solo_seat_test.lua

-- Civ VI returns no value at all for a property nobody has set, not nil: `tonumber` of
-- that is an error.
local function stored(value) if value ~= nil then return value end end
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(path)
	local f = assert(io.open(path)); local text = f:read("*a"); f:close(); return text
end
local packageRoot = arg[1] == "--handoff" and assert(arg[2]) or nil
local stagedHandoff = packageRoot ~= nil
local agents = { ["CivvisSoloSeat.lua"] = "CivvisSoloAdapter.lua", ["CivvisControlAgent.lua"] = "CivvisSoloBody.lua" }
local function run(name, env, before)
	if packageRoot and (stagedHandoff or agents[name]) then
		local chunk = assert(loadfile(packageRoot .. "/" .. (agents[name] or name)))
		setfenv(chunk, env); chunk(); return
	end
	-- The Workshop build puts its loader first. Use the same heartbeat
	-- helper here, with no settings files and the game's own test settings.
	if name == "CivvisSoloLive.lua" or before == "CivvisSoloLive.lua" then
		local original = env.CivvisControlConfig
		local loader = assert(loadstring(read(here .. "/../workshop_loader.lua"), "workshop_loader.lua"))
		setfenv(loader, env); loader()
		env.CivvisControlConfig = original
	end
	local extra = name == "CivvisSoloMark.lua" and env.embedded and read(here .. "/CivvisSoloEmbedded.lua") or ""
	local chunk = assert(loadstring((before and read(here .. "/" .. before) or "") .. extra .. read(here .. "/" .. name), name))
	setfenv(chunk, env); chunk()
end
local function event(list) return { Add = function(f) list[#list + 1] = f end } end
local function fire(list, ...) for _, f in ipairs(list) do f(...) end end

-- Six majors, seat 0 the person, seats 1 and 3 ours. `refuse` counts presses the
-- game turns down before it ends a turn; `set` is a person's own game, where nothing
-- acts without the CIVVIS program (`set.age`: its last beat, nil for none).
local function game(refuse, set, X0)
	local g = { pacts = {}, slot = {}, human = {}, active = nil, localPlayer = 0, refuse = refuse or 0,
		sent = {}, closed = {}, sessions = {}, finished = 0, log = {}, talks = {}, deals = {}, acts = {}, tables = {}, purse = 1000 }
	function g.table(a, b)
		local key = a .. ">" .. b
		g.tables[key] = g.tables[key] or {}
		return g.tables[key]
	end
	local hooks = { started = {}, complete = {}, fought = {}, CivvisSoloPressed = {}, CivvisSoloWar = {}, CivvisSoloPact = {}, activated = {}, deactivated = {}, peek = {}, over = {}, begin = {}, loaded = {}, enacted = {}, shut = {}, said = {}, plays = {}, spares = {}, wants = {}, era = {} }
	-- What the interface asks waits while the game is busy (`busy`, in seconds).
	local queue = {}
	hooks.CivvisSoloCheckMark, hooks.CivvisSoloHeard, hooks.CivvisSoloSettle = {}, {}, {}
	hooks.CivvisSoloDone = {}
	hooks.move, hooks.attack, hooks.done = {}, {}, {}
	hooks.moved, hooks.playback, hooks.warred = {}, {}, {}
	hooks.coreEnd, hooks.coreDeactivated = {}, {}
	local function core(f) if (g.busy or 0) > 0 then queue[#queue + 1] = f else f() end end
	function g.work(dt)
		if not g.busy then return end
		g.busy = g.busy - dt
		if g.busy <= 0 then
			g.busy = nil
			for _, f in ipairs(queue) do f() end
			queue = {}
		end
	end
	g.hooks, hooks.camera, hooks.layer, hooks.icons = hooks, {}, {}, {}
	hooks.layerOff, hooks.iconsOff = {}, {}
	hooks.defeat, hooks.restored, hooks.changed, hooks.published = {}, {}, {}, {}
	g.defeated = {}
	local X = X0 or {}
	g.X = X
	local Players = {}
	for id = 0, 5 do
		g.slot[id] = id == 0 and 3 or 1
		g.human[id] = id == 0
		Players[id] = {
			GetID = function() return id end,
			IsMajor = function() return true end, IsAlive = function() return not g.defeated[id] end,
			IsHuman = function() return g.human[id] end,
			IsTurnActive = function() return g.active == id end,
			IsTurnActiveComplete = function() return g.active == id and not g.changing end,
			GetDiplomaticAI = function() return { GetDiplomaticStateIndex = function(_, target)
				assert(id > 0 and target == 0); return g.mood or 1
			end } end,
			GetDiplomacy = function() return {
				GetMetTurn = function() return g.met or 0 end,
				CanDeclareWarOn = function(_, to, war, all)
					if g.warPermission then return g.warPermission(id, to, war, all) end
					return to ~= 5
				end,
				-- An alliance takes a friendship first, and two friends declare no other.
				IsDiplomaticActionValid = function(_, action, to)
					if to == 5 then return false, { FailureReasons = { "too soon" } } end
					local friends = false
					for _, pact in ipairs(g.pacts) do friends = friends or pact == id .. "+" .. to or pact == to .. "+" .. id end
					if action:find("ALLIANCE") then return friends and not g.noAlliance end
					if action:find("FRIEND") then return not friends end
					return true
				end,
				DeclareWarOn = function(_, to, war, all)
					if not g.ignoreWar then g.war = id .. ">" .. to .. " " .. war .. " " .. tostring(all) end
				end,
				IsAtWarWith = function(_, to) return g.war ~= nil and g.war:find(id .. ">" .. to, 1, true) == 1 end,
				HasMet = function(_, to) return not (g.strangers and g.strangers[to]) end,
				-- The interface has no `HasDeclaredFriendship` (single-20261225T033350Z t65).
				GetDeclaredFriendshipTurn = function(_, to) return g.befriended and g.befriended[id .. "+" .. to] or -1 end,
				GetAllianceType = function(_, to) return g.allied and g.allied[id .. "+" .. to] or -1 end,
				SetHasDeclaredFriendship = function(_, to, yes) assert(yes == true and g.core); g.pacts[#g.pacts + 1] = id .. "+" .. to end,
				SetHasAllied = function(_, to, kind) assert(type(kind) == "number" and g.core); g.pacts[#g.pacts + 1] = id .. "+" .. to .. " " .. kind end,
			} end,
			GetUnits = function() return { Members = function() return pairs({ {}, {} }) end } end,
			GetGovernors = function() return {
				GetGovernorPoints = function() return g.titles or 2 end, GetGovernorPointsSpent = function() return 2 end,
				GetGovernorList = function() return true, { { GetType = function() return 4 end,
					GetNeutralizedTurns = function() return 0 end,
					GetAssignedCity = function() return not g.idle and { GetOwner = function() return id end, GetID = function() return g.post or 7 end } or nil end } } end,
			} end,
		}
	end
	local shared = {
		ExposedMembers = X, Players = Players,
		CivvisControlConfig = set and { RequireHarness = true, RunTag = "single-t", HarnessRun = "single-t", OrdersDb = "/o.sqlite" }
			or { SoloSeats = { 1, 3 }, SoloTurnSeconds = 45 },
		DB = { Query = function(sql)
			-- Exercise the shipped loader with a live companion as well as
			-- the no-settings path that selects the embedded planner.
			if stagedHandoff and set and set.app then
				if sql:find(" AS civvisboot", 1, true) then g.boot = sql:match("'(.-)'"); return {} end
				if g.boot then
					if sql == "PRAGMA database_list" then return {{name="main"}, {name="civvisboot", file=g.boot}} end
					if sql == "DETACH DATABASE civvisboot" then g.boot = nil; return {} end
					if sql:find("sqlite_master", 1, true) then return {{name="config"}} end
					return { {key="HarnessRun", kind="s", value="single-t"},
						{key="OrdersDb", kind="s", value="/o.sqlite"},
						{key="RunTag", kind="s", value="single-t"},
						{key="SoloSharedDeal", kind="b", value="true"},
						{key="SoloNamed", kind="b", value="true"}, {key="SoloRoster", kind="b", value="true"} }
				end
			end
			if sql == "PRAGMA database_list" then
				return { { name = "main" }, g.ping and { name = "civvisping", file = "/o.sqlite" } }
			end
			if sql:find("^ATTACH") then g.ping = true; return {} end
			if sql:find("^DETACH") then g.ping = nil; return {} end
			return { set and { age = set.age } or nil }
		end },
		Locale = { Lookup = function(text) return text end },
		Automation = { Log = function(t) g.log[#g.log + 1] = t end, GetTime = function() return g.now or 0 end },
		SlotStatus = { SS_TAKEN = 3, SS_COMPUTER = 1 },
		CombatVisType = set and set.roles or { ATTACKER = 1, DEFENDER = 2 },
		ActionTypes = { ACTION_ENDTURN = "end" }, InterfaceModeTypes = { SELECTION = "selection" },
		GameInfo = set and set.info or { DiplomaticStates = { { StateType = "DIPLO_STATE_FRIENDLY" }, { StateType = "DIPLO_STATE_NEUTRAL" } }, Alliances = { ALLIANCE_RESEARCH = { Index = 0 } },
			Governors = { GOVERNOR_OWLS_OF_MINERVA = { Index = 4 }, GOVERNOR_THE_DEFENDER = { Index = 0 } },
			GovernorsCannotAssign = set and set.society and function()
				local rows, i = { { GovernorType = "GOVERNOR_THE_DEFENDER", CannotAssign = false }, { GovernorType = "GOVERNOR_OWLS_OF_MINERVA", CannotAssign = true } }, 0;
				return function() i = i + 1; return rows[i] end
			end or nil },
		PlayerConfigurations = setmetatable({}, { __index = function(_, id)
			return { SetSlotStatus = function(_, s) g.slot[id] = s end, GetSlotStatus = function() return g.slot[id] end,
				GetCivilizationTypeName = function() return id == 2 and "CIVILIZATION_KONGO" or "CIVILIZATION_ROME" end,
				GetLeaderTypeName = function()
					if id == 2 then return set and set.leader end
					return "LEADER_TRAJAN"
				end,
				GetCivilizationShortDescription = function() return "Civ " .. id end }
		end }),
		DiplomacyActionTypes = {
			DENOUNCE = "denounces", DECLARE_FRIEND = "befriends",
			SET_DELEGATION = "delegates", SET_EMBASSY = "embassies",
		},
		WarTypes = { SURPRISE_WAR = "surprise", GOLDEN_AGE_WAR = "golden", WAR_OF_RETRIBUTION = "retribution" },
		Network = { BroadcastPlayerInfo = function(id) g.told = id end },
		PlayerManager = {
			SetLocalPlayerAndObserver = function(id)
				g.observer, g.localPlayer = id, id
				if g.lag then g.pendingLocal, g.localPlayer = id, 0 end
			end,
			SetLocalObserverTo = function(id)
				g.pins = (g.pins or 0) + 1
				g.observer = id
			end,
			GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4, 5 } end,
			GetWasEverAliveMajors = function() return { Players[0], Players[1], Players[2], Players[3], Players[4], Players[5] } end,
		},
		DiplomacyManager = {
			FindOpenSessionID = function(a, b) return g.sessions[a .. ">" .. b] or g.sessions[b .. ">" .. a] end,
			CloseSession = function(id)
				g.closed[#g.closed + 1] = id
				g.unheard = nil
				for k, v in pairs(g.sessions) do
					if v == id then
						g.sessions[k] = nil
						-- It ends the turn of a seat that is not marked, at once.
						core(function()
							if g.active and g.active ~= 0 and g.slot[g.active] ~= 3 then g.over = true end
							fire(hooks.shut, id)
						end)
					end
				end
			end,
			RequestSession = function(a, b, kind)
				g.talks[#g.talks + 1] = a .. ">" .. b .. " " .. kind
				g.sessions[a .. ">" .. b] = 90 + b
				-- A question in the same breath as the talk is not heard.
				g.asked = a .. ">" .. b
				-- The person hears it only once the core has something to do.
				if b == 0 then g.unheard, g.saying = a, { Initiator = a, StatementType = kind } end
			end,
			GetKeyName = function(key) return key == "DECLARE_FRIEND" and key or "key " .. key end,
			-- Without effect unless the local player is one of the two.
			SendAction = function(a, b, kind)
				local me = g.localPlayer or 0
				if me == a or me == b then g.acts[#g.acts + 1] = a .. ">" .. b .. " " .. kind end
			end,
		},
		DealManager = { SendWorkingDeal = function(action, a, b)
			local on = {}
			for _, item in ipairs(g.table(a, b)) do on[#on + 1] = item.from .. "x" .. item.amount end
			g.deals[#g.deals + 1] = a .. ">" .. b .. " " .. action .. " " .. table.concat(on, "+") .. (g.slot[a] == 3 and " marked" or "")
			-- What waits is gone only when turned down in a session the other side asked for.
			if action == "inspect" and g.pending == a .. ">" .. b and g.talked == a .. ">" .. b and g.slot[b] == 1 then g.pending = nil end
			if action == "rejected" and g.pending and g.sessions[b .. ">" .. a] then g.pending = nil end
			-- An offer to the person: the game opens the screen for it.
			-- Not for a marked one's: between two people it waits unseen.
			if action == "proposed" and b == 0 and g.slot[a] ~= 3 then core(function() g.sessions[a .. ">0"], g.unheard = 90, a end) end
			if action == "accepted" then core(function() fire(hooks.enacted, a, b) end) end
		end, HasPendingDeal = function(a, b) return g.pending == a .. ">" .. b end,
		ClearWorkingDeal = function(_, a, b) g.tables[a .. ">" .. b] = nil end,
		GetWorkingDeal = function(_, a, b)
			local items = g.table(a, b)
			return { Items = function() local n = 0; return function() n = n + 1; return items[n] end end,
				GetItemCount = function() return #items end, Validate = function()
					if g.validate then g.validate(items) end
				end, IsValid = function() return true end,
				GetItemParent = function(_, item) return item.parent end,
				AddItemOfType = function(deal, kind, from, to, sub, value)
					if kind == "city" and (type(to) ~= "number" or type(sub) ~= "number" or type(value) ~= "number") then
						error("DealItemTypes.CITIES requires 5-arg AddItemOfType(kind, from, to, sub, value)")
					end
					local item = { from = from, to = to, kind = kind, sub = sub, value = value, amount = 0, duration = 0 }
					function item:GetFromPlayerID() return self.from end
					function item:GetType() return self.kind end
					function item:GetSubType() return self.sub end
					function item:GetParameterValue(k) return self[k] end
					function item:SetParameterValue(k, v) self[k] = v end
					function item:GetValueType() return self.value end
					function item:GetAmount() return self.amount end
					function item:GetDuration() return self.duration end
					function item:IsLocked() return self.locked end
					function item:SetLocked(v) self.locked = v end
					function item:SetSubType(v) self.sub = v end
					function item:SetValueType(v)
						self.value = v
						-- Civ VI lays what a city brings with it beside the city.
						if g.cargo and self.kind == "city" and not self.brings then
							self.brings = deal:AddItemOfType("resource", self.from)
							self.brings.value, self.brings.amount, self.brings.duration, self.brings.parent = 7, 1, 30, self
						end
					end
					function item:SetDuration(v)
						if self.kind == "city" then error("SetDuration called on DealItemTypes.CITIES") end
						self.duration = v
					end
					function item:SetAmount(v) self.amount = math.min(v, g.purse) end
					items[#items + 1] = item
					return item
				end }
		end },
		DealDirection = { OUTGOING = "out", INCOMING = "in" }, DealItemTypes = { GOLD = "gold", FAVOR = "favor", RESOURCES = "resource", AGREEMENTS = "agreement", CITIES = "city" },
		DealAgreementTypes = { MAKE_PEACE = 4, ALLIANCE = 6, JOINT_WAR = 8 },
		DealProposalAction = { PROPOSED = "proposed", ADJUSTED = "adjusted", CLOSED = "closed", ACCEPTED = "accepted",
			REJECTED = "rejected", REJECTED_PERMANENT = "never", INSPECT = "inspect" },
		-- `memory`: what the scripts hold, in MB. `stays` of it, 130, stay in use. Civ VI
		-- gives the lower 32 bits of the bytes, with a sign.
		collectgarbage = function(what, size)
			local bytes = (g.memory or 663) * 2^20 % 2^32
			if what == "count" then return (bytes < 2^31 and bytes or bytes - 2^32) / 1024 end
			if what == "step" then
				g.steps, g.stepSize = (g.steps or 0) + 1, size
				if g.noStep then error("step unavailable") end
				if g.swept then g.memory = g.swept; return true end
				return false
			end
			assert(what == "collect"); g.cleared, g.memory = (g.cleared or 0) + 1, g.stays or 130
		end,
		UnitManager = { FinishMoves = function() g.finished = g.finished + 1 end, GetUnit = function(owner, id) return g.found and g.found(owner, id) end },
		Game = { GetCurrentGameTurn = function() return g.turn or 7 end, GetMaxGameTurns = function() return 250 end,
			IsVictoryEnabled = function(name) assert(not g.odd); return name ~= "VICTORY_CULTURE" end, GetLocalPlayer = function() return g.localPlayer end,
			GetLocalObserver = function() return g.observer or g.localPlayer end,
			GetEmergencyManager = function() return { GetEmergencyInfoTable = function() return g.emergencies or {} end } end },
		GameConfiguration = { IsHotseat = function() return false end, IsAnyMultiplayer = function() return set ~= nil and set.online == true end,
			GetValue = function(key)
				-- Civ VI answers with no value at all, not nil, for a setting the game was
				-- not begun with, and `tostring()` of that is an error.
				if key == "CIVVIS_LIVE_RULES" then
					if set and set.liveRules ~= nil then return set.liveRules end
					return
				end
				if key == "CIVVIS_HIDE_HUD" then
					if set and set.hideHUD ~= nil then return set.hideHUD end
					return
				end
				if key == "CIVVIS_ANIMATIONS" then
					if set and set.animations ~= nil then return set.animations end
					return
				end
				if key == "RULESET" then return set and set.rules or "RULESET_EXPANSION_2" end
				if key == "CIVVIS_LINEUP" or key == "CIVVIS_BONUSES" then
					local value = set and set[key == "CIVVIS_LINEUP" and "lineup" or "bonuses"]
					if value ~= nil then return value end
					return
				end
				return "shipped"
			end },
		PlayerOperations = { EXECUTE_SCRIPT = "script" },
		UI = { IsGameCoreBusy = function() return (g.busy or 0) > 0 end,
		IsProcessingMessages = function() return g.processing == true end,
		GetMapLookAtWorldTarget = function() return 117, 34 end, GetMapZoom = function() return 0.45 end,
		GetPlotCoordFromWorld = function(x, y) assert(x == 117 and y == 34); return 11, 3 end,
		LookAtPlot = function(x, y, zoom, _, now) g.camera = { x, y, zoom, now } end,
		-- Only the core runs these scripts, and only for a seat whose turn it is.
		RequestPlayerOperation = function(id, operation, order)
			assert(operation == "script" and hooks[order.OnStart])
			if g.shut then return end
			core(function()
				if g.active ~= id then return end
				g.core = true; fire(hooks[order.OnStart], id, order); g.core = nil
				if g.unheard then
					g.woken = (g.woken or 0) + 1
					if not g.deaf then local from = g.unheard; g.unheard = nil; fire(hooks.said, from, 0, g.saying) end
				end
			end)
		end, RequestAction = function(action)
			g.sent[#g.sent + 1] = { action = action, as = g.localPlayer }
			if g.refuse > 0 then g.refuse = g.refuse - 1; return end
			if g.pending and not g.lenient then return end
			if g.localPlayer == g.active then g.over = true end
		end, HasSentTurnComplete = function() return g.over == true or (g.localPlayer == 0 and g.active ~= 0) end,
		GetInterfaceMode = function() return "move" end },
		GameEvents = { PlayerTurnStarted = event(hooks.started), PlayerTurnStartComplete = event(hooks.complete),
			CivvisSoloCheckMark = event(hooks.CivvisSoloCheckMark),
			CivvisSoloDone = event(hooks.CivvisSoloDone),
			CivvisSoloHeard = event(hooks.CivvisSoloHeard), CivvisSoloSettle = event(hooks.CivvisSoloSettle),
			OnCombatOccurred = event(hooks.fought), CivvisSoloPlays = event(hooks.plays), CivvisSoloSpares = event(hooks.spares), CivvisSoloWants = event(hooks.wants),
			CivvisSoloPressed = event(hooks.CivvisSoloPressed), CivvisSoloWar = event(hooks.CivvisSoloWar), CivvisSoloPact = event(hooks.CivvisSoloPact) },
		Events = { PlayerTurnActivated = event(hooks.activated), GameEraChanged = event(hooks.era),
			LocalPlayerChanged = set and set.changes and event(hooks.changed),
			GameCoreEventPublishComplete = set and set.changes and event(hooks.published),
			GameCoreEventPlaybackComplete = set and set.changes and event(hooks.playback),
			UnitMoved = event(hooks.moved),
			UnitMoveComplete = event(hooks.move), CombatVisBegin = event(hooks.attack), CombatVisEnd = event(hooks.done), PlayerTurnDeactivated = event(hooks.deactivated),
			PlayerDefeat = event(hooks.defeat), PlayerRestored = event(hooks.restored),
			LocalPlayerTurnEnd = event(hooks.over), LocalPlayerTurnBegin = event(hooks.begin), Camera_Updated = event(hooks.camera), LensLayerOn = event(hooks.layer), LoadGameViewStateDone = event(hooks.loaded), LoadScreenClose = event(hooks.loaded),
			LensLayerOff = event(hooks.layerOff),
			DiplomacyDealEnacted = event(hooks.enacted), DiplomacySessionClosed = event(hooks.shut),
			DiplomacyStatement = event(hooks.said), DiplomacyDeclareWar = event(hooks.warred) },
		Keys = { VK_ESCAPE = 27 },
		Controls = { TurnWait = { SetHide = function(_, hide) g.cover = not hide end },
			NoticeText = { SetText = function(_, text) g.text = text end },
			Notice = { SetHide = function(_, hide) g.notice = not hide and g.text or nil end } },
		LuaEvents = { PlotInfo_ShowYieldIcons = event(hooks.icons), PlotInfo_HideYieldIcons = event(hooks.iconsOff),
			CivvisControlPeek = setmetatable({ Add = function(f) hooks.peek[#hooks.peek + 1] = f end },
			{ __call = function() fire(hooks.peek) end }), CivvisControlPulse = function() end },
	}
	-- The tests of the switch of the local player ask for it.
	X.CivvisSoloSwitch = set and set.changes and not set.quiet or nil
	g.shared = shared
	local function context(more) return setmetatable(more or {}, { __index = function(_, k)
		local v = shared[k]; if v == nil then return _G[k] end; return v
	end }) end
	if set and (set.embedded or set.app) then
		shared.embedded = true
		if set.app then
			shared.CivvisControlConfig.SoloNamed, shared.CivvisControlConfig.SoloRoster = true, true
			shared.CivvisControlConfig.SoloSharedDeal = not set.legacy
		end
		shared.CivvisControlConfig.SoloDeploymentLanes = {jack="civvis"}
		shared.include = function(name)
			assert(name == "CivvisPlanner")
			shared.CivvisPlanner = {version=1, new=function()
				return {decide=function(_, input) set.asked = input; return set.response end}
			end}
		end
		X.CivvisRivalsAgent = function(id) return "jack", true end
	end
	-- The gameplay script and the interface can hear the turn end at different times.
	run("CivvisSolo.lua", context({ Events = {
		LocalPlayerTurnEnd = event(hooks.coreEnd), PlayerTurnDeactivated = event(hooks.coreDeactivated) } }))
	local marker = context({ ContextPtr = { SetUpdate = function(_, f) g.frame = function(dt) g.talked = g.asked; f(dt); g.work(dt) end end, SetHide = function(_, hide) g.hidden = hide end,
		SetShutdown = function(_, f) g.shutdown = f end,
		SetInputHandler = function(_, f) g.input = f end,
		-- A leader's screen is up while the person hears one out.
		LookUpControl = function(_, path)
			if g.hudControls and g.hudControls[path] then return g.hudControls[path] end
			if path == "/InGame/TopOptionsMenu" then return g.menu end
			if g.menu and path:find("^/InGame/TopOptionsMenu/") then return g.menu:LookUpControl(path:match("/([^/]+)$")) end
			if path == "/InGame/HUD" then return { GetAlpha = function() return g.alpha or 0.7 end,
				SetAlpha = function(_, v) g.alpha = v end } end
			return (path:find("Action") or path:find("EndGame")) and { IsHidden = function()
			if path:find("Container$") then return g.blank == true or not path:find("Conversation") end
			if path:find("EndGame") then return not g.ending end
			if g.unheard then return true end
			for key in pairs(g.sessions) do if key:find("0") then return false end end
			return true
		end } or nil end } })
	run("CivvisSoloMark.lua", marker, "CivvisSoloLive.lua")
	g.scheduler = marker.CivvisEmbedded
	g.agent = context({ CivvisControlConfig = { SoloSeat = true, HotseatSeat = 1, HotseatSeats = { 1, 2, 4 } } })
	run("CivvisSoloSeat.lua", g.agent)
	if set and set.embedded then
		g.ports = {}
		for id=1,5 do
			local port = X.CivvisSoloPlanner.connect(id, {})
			g.ports[id] = port
			port.loaded()
			if id == 1 then g.agent.CivvisSolo.channel = port end
		end
	end
	-- The engine of another seat, to answer it.
	function g.other(id)
		local a = context({ CivvisControlConfig = { SoloSeat = true, HotseatSeat = id, HotseatSeats = { 1, 2, 4 } } })
		run("CivvisSoloSeat.lua", a)
		return a
	end
	-- The game opens a turn: as a person's when the seat was marked before it.
	function g.open(id)
		g.active, g.over, g.human[id] = id, nil, g.slot[id] == 3
		-- Civ VI tells the interface that the person's turn begins before the scripts of the
		-- game core hear of it, and that it is open last of all (asktrial of 2027-01-01).
		if id == 0 then fire(hooks.begin) end
		fire(hooks.started, id); fire(hooks.complete, id)
		if not g.opening then fire(hooks.activated, id) end
		-- `told` is the last seat whose mark changed. The first rival's does as the
		-- person's turn opens. What matters is what happens from there.
		if id == 0 and g.told == 1 then g.told = nil end
		-- What waited for the person comes up while the core opens their turn.
		if g.unheard and not g.deaf then local from = g.unheard; g.unheard = nil; fire(hooks.said, from, 0, g.saying) end
	end
	function g.close(id)
		g.active = nil
		-- The person's end of turn reaches the interface before the next turn opens.
		if id == 0 then fire(hooks.over) end
		fire(hooks.deactivated, id)
	end
	-- The person's turn, and seat 1's after it.
	function g.toFirst() g.open(0); g.close(0); g.open(1) end
	return g
end

-- Exercise this on the actual files in the public upload too. A successful
-- End Turn says nothing about what the person could see or hear meanwhile.
local function privacy(embedded, yields, volume, quit, changes, hideHUD)
	local set = embedded and { embedded = true, lineup = "site" } or { app = true, age = 1, lineup = "mixed" }
	set.changes, set.hideHUD = changes, hideHUD
	local h = game(0, set)
	local on, city, writes, now, original = yields, not yields, 0, {}, {}
	local shared = h.shared
	for _, bus in ipairs({"SFX Volume", "Speech Volume", "Ambience Volume"}) do
		now[bus], original[bus] = volume, volume
	end
	local function exact(expected)
		for bus, initial in pairs(original) do
			assert(now[bus] == (expected or initial), bus .. " at " .. tostring(now[bus]))
		end
	end
	local hides, cityHides = 0, 0
	local function toggle(layer, value)
		if layer == 71 and not value then hides = hides + 1 end
		if layer == 72 and not value then cityHides = cityHides + 1 end
		if layer == 71 then on = value else assert(layer == 72); city = value end
		fire(value and h.hooks.layer or h.hooks.layerOff, layer)
	end
	local function refreshIcons()
		-- PlotInfo has switched the layer on. Its LensLayerOn event
		-- can be a draw later than the minimap request.
		local before = hides
		on = true
		fire(h.hooks.icons)
		assert(not on, "yield icons exposed before LensLayerOn")
		fire(h.hooks.layer, 71)
		assert(not on and hides == before + 1, "late event hid the same layer twice")
	end
	shared.UILens = {
		CreateLensLayerHash = function(name) return ({Yield_Icons = 71, City_Yields = 72})[name] end,
		IsLayerOn = function(layer) if layer == 71 then return on end; assert(layer == 72); return city end,
		ToggleLayerOff = function(layer) toggle(layer, false) end,
		ToggleLayerOn = function(layer) toggle(layer, true) end,
	}
	shared.Options = {
		GetAudioOption = function(group, bus) assert(group == "Sound"); return now[bus] end,
		SetAudioOption = function(group, bus, value, save)
			assert(group == "Sound" and original[bus] and save == 0)
			if h.rejectRestore and value > 0 then error("audio busy") end
			writes = writes + 1; now[bus] = value
		end,
	}
	local added, restored = 0, 0
	local panel = {
		ClearNotifications = function() end,
		OnNotificationAdded = function(id) if id == h.localPlayer then added = added + 1 end end,
		OnNotificationDismissed = function() end,
		OnLocalPlayerChanged = function() restored = restored + 1 end,
	}
	setmetatable(panel, { __index = function(_, key) return shared[key] or _G[key] end })
	run("NotificationPanel_Civvis.lua", panel)
	fire(h.hooks.loaded); h.toFirst()
	assert((h.X.CivvisSoloApp ~= nil) == (not embedded), "wrong planner path for the handoff test")
	panel.OnNotificationAdded(0, 17)
	assert(added == 1 and writes == 0 and on == yields)
	local switch = shared.PlayerManager.SetLocalPlayerAndObserver
	if changes then
		-- Gameplay finishes the whole operation before either change is
		-- published to the UI. Nothing may fade while the request waits.
		local queued = {}
		local message
		if changes == "late" then
			h.X.CivvisSoloOpen.words = {function() message = h.localPlayer end}
		end
		shared.PlayerManager.SetLocalPlayerAndObserver = function(id)
			queued[#queued + 1] = id
			switch(id)
		end
		h.agent.UI.RequestAction("end")
		for _ = 1, 12 do
			h.frame(.05)
			assert(h.localPlayer == 0 and (h.alpha or .7) == .7 and not h.cover and on == yields and writes == 0)
			if #queued > 0 then break end
		end
		assert(table.concat(queued, ",") == "1,0" and #h.sent == 0 and h.X.CivvisSoloViewer == 0)
		assert(not h.pins and h.observer == 0, "the paired return already restores the observer")
		assert(message == (changes == "late" and 1 or nil))
		-- The guard is armed while the human is still looking around.
		if yields then fire(h.hooks.icons); assert(on and hides == 0) end
		fire(h.hooks.layer, yields and 71 or 72)
		assert(on == yields and city ~= yields and hides == 0, "covered the person before the switch")
		fire(h.hooks.changed, 0) -- an echo before the first change
		h.frame(.5); h.frame(.5)
		assert(h.X.CivvisSoloViewer == 0 and #h.sent == 0 and writes == 0, "slow pending publication")
		local previous = h.X.CivvisSoloOpen
		if changes == "delayed" then
			-- On Windows turn 93 the first change arrived with no guard.
			-- Publish after the callback wait and before the next request.
			for _ = 1, 3 do h.frame(.04) end
			assert(previous.presses == 1 and not previous.prepared)
			assert(h.X.CivvisSoloViewer == 0 and h.X.CivvisSoloHandoff == previous,
				"lost the guard before the late player change")
			assert((h.alpha or .7) == .7 and on == yields and writes == 0)
		end
		if changes == "late" then
			-- A queued embassy finished the turn in gameplay. Six updates
			-- into the next seat the UI finally published the old changes.
			h.close(1); h.open(2)
			for _ = 1, 6 do h.frame(.01) end
			assert(h.X.CivvisSoloOpen ~= previous and h.X.CivvisSoloHandoff == previous)
			assert(h.X.CivvisSoloViewer == 0 and (h.alpha or .7) == .7 and writes == 0)
		end
		h.processing = true
		local expectedIcons, expectedCity = on, city
		-- A last hotkey or city preview while the person is still
		-- local, with no intervening update to sample the new state.
		if changes == "key" then
			expectedIcons, on = not on, not on
			fire(on and h.hooks.icons or h.hooks.iconsOff)
		elseif changes == "preview" then
			expectedCity = not city
			toggle(72, expectedCity)
		end
		assert(on == expectedIcons and city == expectedCity)
		for _, id in ipairs(queued) do
			h.localPlayer = id
			-- The ID is already the rival's. MinimapPanel or the lens
			-- can run before our LocalPlayerChanged or publication hook.
			if id == 1 and changes == "pending" then
				-- The game changed both layers. Neither event has arrived.
				on, city = not on, not city
			elseif id == 1 and changes == "hide" then
				on = false
				fire(h.hooks.iconsOff)
				assert(not city and h.alpha == 0, "the other yield layer stayed up")
			elseif id == 1 and changes == "clear" then
				toggle(72, false)
				assert(not on and h.alpha == 0, "map yields survived the first lens callback")
			end
			if id == 1 and (changes == "icons" or changes == "layer" or changes == "banner"
					or changes == "key" or changes == "preview") then
				if changes == "icons" or changes == "key" then refreshIcons()
				else toggle(changes == "layer" and 71 or 72, true) end
				assert(not on and not city and h.alpha == 0, "yield refresh beat the player change")
				local before = cityHides
				fire(h.hooks.layer, 72)
				assert(cityHides == before, "late lens notification hid city yields twice")
				assert(#h.sent == 0 and writes == 0, "a lens event must not submit or mute")
			end
			if id == 1 and (changes == "early" or changes == "lasting") then
				-- Turn 215, last rival. The local ID was visible at
				-- publication one update before either player change.
				fire(h.hooks.published)
				assert(h.alpha == 0 and not on and not city and h.input(nil, 65))
				h.frame(.01)
				assert(writes == 0 and #h.sent == 0)
				if changes == "lasting" then
					h.frame(.01)
					assert(writes == 3 and #h.sent == 0)
					exact(0)
				end
			end
			-- The panel can run on either side of the controller.
			local after = (id == 0 and changes == "late") or changes == "controller"
			if after then
				fire(h.hooks.changed, id)
				if id == 1 and changes == "controller" then
					assert(h.alpha == 0 and not on and not city and #h.sent == 1)
					on, city = true, true -- a repaint before the panel sees the switch
				end
			end
			local sent, muted = #h.sent, writes
			panel.OnLocalPlayerChanged(id)
			-- On Windows the panel can run before both the handoff
			-- observer and the controller, in the same publication.
			if id == 1 then
				assert(h.alpha == 0 and not on and not city and h.input(nil, 65),
					"rival visible after the notification panel saw the switch")
			end
			assert(#h.sent == sent and writes == muted, "the panel must not submit or mute")
			panel.OnNotificationAdded(id, 18)
			if id == 1 and changes == "redraw" then
				-- Another listener can repaint before LensLayerOn arrives.
				on, city = true, true
			end
			if not after then
				if embedded then fire(h.hooks.changed, id) else fire(h.hooks.changed) end
			end
			if id == 1 then
				assert(h.alpha == 0 and not on and not city and h.input(nil, 65))
				assert(added == 1 and restored == 0)
				refreshIcons()
				fire(h.hooks.changed, id)
				-- Only a change to the human list warrants a replay.
				panel.OnNotificationDismissed(1, 18)
				if not yields then
					if embedded then panel.OnNotificationAdded(0, 19) else panel.OnNotificationDismissed(0, 17) end
				end
				if changes == "publish" or changes == "return" then
					-- PlotInfo can run after our ShowYieldIcons listener.
					-- Neither layer has delivered LensLayerOn yet.
					local actions = #h.sent
					fire(h.hooks.icons)
					on, city = true, true
					if changes == "publish" then
						fire(h.hooks.published)
						assert(not on and not city, "a late repaint reached the end of publication")
						local a, b = hides, cityHides
						fire(h.hooks.published)
						assert(hides == a and cityHides == b, "hid inactive layers twice")
					end
					assert(#h.sent == actions and writes == 0)
				end
			end
			exact(id == 1 and changes == "lasting" and 0 or nil)
		end
		h.processing = nil
		assert(not h.X.CivvisSoloHandoff and h.X.CivvisSoloViewer == nil)
		assert(previous.returned == h.X.CivvisSoloMark and previous.returned)
		assert(on == expectedIcons and city == expectedCity and added == 2, "restore the person's latest yields")
		assert(restored == (yields and 0 or 1), "refresh only a changed panel")
		assert(h.alpha == .7 and not h.cover and not h.input(nil, 65))
		if changes == "late" then
			assert(#h.sent == 0 and not h.over, "late playback must not end the new turn")
		else
			assert(h.over and #h.sent == 1 and h.sent[1].as == 1 and h.slot[1] == 3)
			-- A satellite revealed the whole map. Civ VI reported the
			-- time to publish its visibility events on the NEXT update,
			-- before the accepted End Turn reached gameplay.
			h.frame(.007); h.frame(2.7)
			if changes == "delayed" then h.frame(.09) end
			assert(previous.presses == 1 and not previous.asked and h.alpha == .7 and #h.sent == 1)
			h.close(1); h.open(2); h.frame(.05)
		end
		assert(h.slot[1] == 1 and h.localPlayer == 0 and h.observer == 0 and h.alpha == .7)
		assert(writes == (changes == "lasting" and 6 or 0))
		return
	end
	local borrowed = 0
	shared.PlayerManager.SetLocalPlayerAndObserver = function(id)
		-- A later frame is too late. Check outside the controller's pcall below.
		if id > 0 then
			borrowed = borrowed + 1
			h.exposed = h.exposed or on or city or h.alpha ~= 0
			for _, value in pairs(now) do if value ~= 0 then h.exposed = true end end
		end
		switch(id)
		panel.OnLocalPlayerChanged(id)
		panel.OnNotificationAdded(id, 18)
	end
	h.agent.UI.RequestAction("end")
	for _ = 1, 12 do h.frame(0.1) end
	assert(borrowed == 1 and not h.exposed and h.over, "the rival became local before the shield was ready")
	assert(not on and added == 1 and restored == 0 and h.observer == 0 and h.pins == 1,
		"a longer switch must keep the person's observer and alerts")
	exact(0)
	-- A lens refresh can re-enable yields before the next frame.
	refreshIcons()
	toggle(71, true); toggle(72, true); assert(not on and not city, "yield flash on a lens refresh")
	on = true; h.frame(.05); assert(not on, "a silent yield reset lasted into the next frame")
	if quit then
		if volume > 0 then
			-- Load Game before the old context's delayed shutdown.
			game(0, set, h.X)
			exact(); assert(on == yields and city ~= yields and h.X.CivvisSoloViewer == nil)
			h.X.CivvisSoloViewer = 4
			h.shutdown()
			assert(h.X.CivvisSoloViewer == 4)
			h.X.CivvisSoloViewer = nil
		else
			h.shutdown()
		end
	else
		-- Allow the person to enter Options without ever saving temporary silence.
		h.menu = {IsHidden = function() return true end, LookUpControl = function() end}
		shared.UIManager = { IsInPopupQueue = function(_, menu) return menu == h.menu end }
		h.frame(0.05); exact(); assert(not on)
		h.menu.IsHidden = function() return false end
		h.frame(0.05); exact(); assert(not on)
		if volume > 0 then original["SFX Volume"], now["SFX Volume"] = 31, 31 end
		h.menu = nil; h.frame(.05); exact(0)
		h.close(1); h.open(2)
		assert(h.localPlayer == 0 and added == 2 and restored == 1, "the person's panel must still refresh")
		h.processing = true; h.frame(0.1); assert(not on and h.alpha == 0); exact(0)
		h.processing, h.rejectRestore = false, true
		h.frame(.1); h.rejectRestore = nil; h.frame(.1)
		if hideHUD then assert(not on and not city and h.cover)
		else assert(on == yields and city ~= yields) end
		assert(h.alpha > 0); exact()
		-- A second handoff interrupts the fade. A delayed End Turn can
		-- leave a player local across several updates.
		h.X.CivvisSoloClose(2, "agent")
		for _ = 1, 12 do h.frame(0.1) end
		assert(borrowed == 2 and not h.exposed and h.localPlayer == 2 and not on and added == 2)
		exact(0)
		h.close(2); h.open(0); h.frame(0.1)
	end
	assert(on == yields and city ~= yields and h.alpha == 0.7 and not h.cover, "restore the person's original map")
	exact()
	if volume == 0 then assert(writes == 0, "leave a muted bus alone") end
	panel.OnNotificationAdded(h.localPlayer, 19)
	assert(added == (quit and 2 or 4), "a stale guard hid a later notification")
end
for _, embedded in ipairs({true, false}) do
	for _, initial in ipairs({true, false}) do
		privacy(embedded, initial, 73, false, true)
		privacy(embedded, initial, 73, false, "controller")
		privacy(embedded, initial, 73, false, "redraw")
		privacy(embedded, initial, 73, false, "publish")
		privacy(embedded, initial, 73, false, "return")
		privacy(embedded, initial, 73, false, "late")
		privacy(embedded, initial, 73, false, "delayed")
		privacy(embedded, initial, 73, false, "early")
		privacy(embedded, initial, 73, false, "icons")
		privacy(embedded, initial, 73, false, "layer")
		privacy(embedded, initial, 73, false, "banner")
		privacy(embedded, initial, 73, false, "key")
		privacy(embedded, initial, 73, false, "preview")
		privacy(embedded, initial, 73, false, "pending")
		privacy(embedded, initial, 73, false, "hide")
		privacy(embedded, initial, 73, false, "clear")
		privacy(embedded, initial, 73, false, "lasting")
		for _, quit in ipairs({true, false}) do
			privacy(embedded, initial, 73, quit)
			privacy(embedded, initial, 73, quit, nil, true)
			privacy(embedded, initial, 0, quit)
		end
	end
end
-- A single wait can span several switches, an empty gap between seats
-- and the turn of an ordinary Firaxis player. No flash in any of them.
for _, case in ipairs({"normal", "delayed", "app", "reload", "quit", "defeat", "ending", "no begin", "off", "zero", "old"}) do
	local set = case == "app" and {app=true, age=1, lineup="mixed"} or {embedded=true, lineup="site"}
	set.changes, set.hideHUD = true, ({app=1, off=false, zero=0})[case]
	if set.hideHUD == nil and case ~= "old" then set.hideHUD = true end
	local h, on, writes = game(0, set), {Yield_Icons=true, City_Yields=false}, 0
	h.hudControls = {}
	for _, group in ipairs({"HUD", "PartialScreens", "TopLevelHUD", "WorldViewControls"}) do
		h.hudControls["/InGame/" .. group] = {
			x=11, y=-7, alpha=.8, moves=0,
			GetOffsetX=function(c) return c.x end, GetOffsetY=function(c) return c.y end,
			SetOffsetVal=function(c,x,y) c.x,c.y,c.moves=x,y,c.moves+1 end,
			GetAlpha=function(c) return c.alpha end, SetAlpha=function(c,v) c.alpha=v end,
		}
	end
	h.shared.UILens = {
		CreateLensLayerHash=function(name) if on[name] ~= nil then return name end end,
		IsLayerOn=function(layer) return on[layer] end,
		ToggleLayerOff=function(layer) on[layer],writes=false,writes+1 end,
		ToggleLayerOn=function(layer) on[layer],writes=true,writes+1; fire(h.hooks.layer,layer) end,
	}
	local function check(moves, count)
		local hidden = moves == 1
		assert((h.cover or false) == hidden and not on.City_Yields and on.Yield_Icons ~= hidden, case .. " layers")
		assert(writes == count, case .. " repainted yields")
		for _, c in pairs(h.hudControls) do
			assert(c.x == 11 and c.moves == moves and c.alpha == .8 and
				((hidden and c.y > 10000) or (not hidden and c.y == -7)), case .. " moved HUD")
		end
	end
	fire(h.hooks.loaded); h.toFirst(); check(0,0)
	h.frame(.05)
	if set.hideHUD == true or set.hideHUD == 1 then
		check(1,1)
		assert(not h.input(nil, 65) and not h.input(nil, 27) and not h.X.CivvisSoloViewer)
		h.agent.UI.RequestAction("end")
		for _ = 1,12 do h.frame(.05); if h.X.CivvisSoloHandoff then break end end
		assert(h.X.CivvisSoloHandoff)
		h.localPlayer=1; fire(h.hooks.changed,1); h.frame(.06)
		assert(h.input(nil,65) and not h.input(nil,27) and h.cover and not on.Yield_Icons)
		h.localPlayer=0; fire(h.hooks.changed,0); check(1,1)
		-- MinimapPanel reapplies the user's setting after the
		-- return. LensLayerOn can arrive a full update later.
		if case == "delayed" then
			on.Yield_Icons = true; fire(h.hooks.icons); check(1,2)
			h.frame(.01); fire(h.hooks.layer, "Yield_Icons"); check(1,2)
		end
		h.close(1); h.X.CivvisSoloRelease(); h.frame(.15)
		if case ~= "delayed" then
			check(1,1)
			on.City_Yields=true; fire(h.hooks.layer, "City_Yields")
		end
		h.open(2); h.frame(.5); check(1,2)
		if case == "quit" then h.shutdown()
		elseif case == "reload" then game(0, set, h.X); check(2,3); h.shutdown()
		elseif case == "ending" then h.ending = true; h.frame(.05); h.frame(.05)
		else
			h.close(2); h.X.CivvisSoloRelease(); h.frame(.05); check(1,2)
			h.X.CivvisSoloSeats[3], h.slot[3] = nil, 1
			h.open(3); assert(not h.X.CivvisSoloOpen); h.frame(.5); check(1,2); h.close(3)
			if case == "defeat" then h.defeated[0]=true
			elseif case == "no begin" then h.active=0
			else h.open(0); check(2,3) end
			h.frame(.05)
		end
		fire(h.hooks.icons); check(2,3)
		assert(not h.X.CivvisSoloRestore)
	else fire(h.hooks.icons); check(0,0) end
end
-- WorldInput.lua:4032-4038 sends the layer event before updating the
-- preference. The HUD can be hidden while the person uses that hotkey.
for _, case in ipairs({"change", "twice", "lens", "unavailable", "missing"}) do
	for _, initial in ipairs({false, true}) do
		local h = game(0, {embedded=true, lineup="site", changes=true, hideHUD=true})
		local on, preference = initial, initial
		local busy, reads, writes = false, 0, 0
		if case == "lens" then preference = not initial end
		h.shared.UserConfiguration = {ShowMapYield = function(...)
			if select("#", ...) > 0 then writes = writes + 1 end
			reads = reads + 1
			if busy then error("options unavailable") end
			if case == "missing" then return end
			return preference
		end}
		h.shared.UILens = {
			CreateLensLayerHash=function(name) return name == "Yield_Icons" and 71 or nil end,
			IsLayerOn=function(layer) assert(layer == 71); return on end,
			ToggleLayerOff=function() on=false end, ToggleLayerOn=function() on=true end,
		}
		fire(h.hooks.loaded); h.toFirst(); h.frame(.05)
		assert(h.cover and not on and not h.input(nil, 89))
		local presses = case == "lens" and 0 or case == "twice" and 2 or 1
		for _ = 1, presses do
			on = not preference
			fire(on and h.hooks.icons or h.hooks.iconsOff)
			preference = not preference
			assert(not on and h.cover, "a hotkey exposed yields during the wait")
		end
		h.close(1); h.X.CivvisSoloRelease(); h.frame(.05)
		assert(reads == 1, "polled the yield option while waiting")
		busy = case == "unavailable"
		h.open(0); h.frame(.05)
		assert(reads == (case == "missing" and 1 or 2))
		local expected = initial
		if case == "change" then expected = not initial end
		assert(not h.cover and on == expected and writes == 0, case .. " restored the wrong yield layer")
	end
end
-- MinimapPanel plays a sound on each change. An independent map layer
-- left on between turns used to give two sounds per opponent. Cover it
-- before any separate publication or draw. Yields are always private.
for _, mode in ipairs({"pair", "publish", "frame", "early", "new", "refresh", "modal", "no hook", "observer", "city"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	local hooks, ui = h.hooks, h.shared
	local static = {"Hex_Coloring_Continent", "Hex_Coloring_Appeal_Level",
		"Hex_Coloring_Owning_Civ", "Hex_Coloring_Government"}
	local other = {"Yield_Icons", "City_Yields", "Hex_Coloring_Water_Availablity", "Hex_Coloring_Religion"}
	local on, changes = {}, {}
	for _, list in ipairs({static, other}) do
		for _, name in ipairs(list) do on[name], changes[name] = true, 0 end
	end
	local function toggle(name, value)
		changes[name] = changes[name] + 1
		on[name] = value
		if value then fire(hooks.layer, name) end
	end
	ui.UILens = {
		CreateLensLayerHash = function(name) if changes[name] then return name end end,
		IsLensActive = function(name) return name == "Default" and mode ~= "modal" end,
		IsLayerOn = function(name) return on[name] end,
		ToggleLayerOff = function(name) toggle(name, false) end,
		ToggleLayerOn = function(name) toggle(name, true) end,
	}
	ui.UI.GetInterfaceMode = function() return "selection" end
	if mode == "no hook" then ui.Events.GameCoreEventPublishComplete = nil end
	if mode == "observer" then ui.Game.GetLocalObserver = function() return 3 end end
	if mode == "city" then ui.UI.GetHeadSelectedCity = function() return {GetOwner=function() return 2 end} end end
	if mode == "new" then on[static[1]] = false end
	fire(hooks.loaded); h.toFirst()
	h.agent.UI.RequestAction("end")
	local open = h.X.CivvisSoloOpen
	for _ = 1, 12 do h.frame(.05); if open.prepared then break end end
	assert(open.paired and open.prepared and #h.sent == 0)
	h.localPlayer = 1
	if mode == "early" then fire(hooks.published) end
	fire(hooks.changed, 1)
	if mode == "publish" then fire(hooks.published) end
	if mode == "frame" then h.frame(.05) end
	if mode == "new" or mode == "refresh" then
		toggle(static[1], true)
		assert(not on[static[1]], "a new layer while the rival is local")
	end
	for _, name in ipairs(other) do assert(not on[name] and changes[name] == 1, mode .. name) end
	local cover = mode ~= "pair" and mode ~= "new" and mode ~= "refresh"
	if cover then for _, name in ipairs(static) do assert(not on[name], mode .. name) end end
	h.localPlayer = 0
	fire(hooks.changed, 0)
	for _, name in ipairs(other) do assert(on[name] and changes[name] == 2, mode .. name) end
	for i, name in ipairs(static) do
		local count = cover and 2 or 0
		if i == 1 and mode == "new" then count = 2 end
		if i == 1 and mode == "refresh" then count = 3 end
		assert(on[name] == (i ~= 1 or mode ~= "new") and changes[name] == count, mode .. name)
	end
	assert(#h.sent == 1 and h.sent[1].as == 1 and h.alpha == .7)
end

-- A suspended map read gets a poll every draw, including on a
-- 120 Hz display. Once finished, ordinary polls keep their cadence.
do
	local h = game(0, {embedded=true, lineup="site", changes=true, quiet=true})
	fire(h.hooks.loaded); h.toFirst()
	local polls, open = 0, h.X.CivvisSoloOpen
	h.hooks.peek[#h.hooks.peek+1] = function()
		assert(open.polling and not open.readSlice)
		open.readSlice, polls = 100, polls + 1
	end
	open.reading = true
	for _ = 1, 6 do h.frame(1/120) end
	assert(polls == 6 and not open.polling and not open.readSlice, "map scan skipped a draw or retained the deadline")
	open.reading = nil
	for _ = 1, 6 do h.frame(1/120) end
	assert(polls == 8, "ordinary polls accelerated")
end

-- Rivals end their turns without the local player ever changing: every
-- change stops the game while it sends the whole known map again. The seat is let go
-- and its talk closed in one update, and End Turn stays the way out of all the rest.
for _, embedded in ipairs({true, false}) do
	for _, mode in ipairs({"quiet", "two", "alone", "met", "society", "societyString", "mission", "deaf", "refused", "late", "words", "talking", "early", "title", "idle",
		"standard", "unknown", "neutralized", "spentOut", "promotable", "appointable", "missingRow", "drag", "placing", "placingLate", "hiccup",
		"battle", "pending", "stuck", "slowEnd", "endless"}) do
		local settings = embedded and {embedded=true, lineup="site"} or {app=true, age=1, lineup="mixed"}
		if mode == "standard" then settings.rules = "RULESET_STANDARD" end
		settings.changes, settings.quiet, settings.society = true, true, (mode == "society" or mode == "societyString")
		local h = game(0, settings)
		fire(h.hooks.loaded); h.toFirst()
		local open, shared = h.X.CivvisSoloOpen, h.shared
		local switches, settled, repaints, mixer = 0, 0, 0, 0
		local function painted() repaints = repaints + 1 end
		-- InGame.xml:17-18 includes the resource icons under WorldViewControls.
		h.hudControls = {}
		for _, group in ipairs({"HUD", "WorldViewControls"}) do
			h.hudControls["/InGame/" .. group] = {GetAlpha=function() return 1 end, SetAlpha=painted}
		end
		shared.UILens = {CreateLensLayerHash=function(name) return name end,
			IsLayerOn=function(name) return name == "Yield_Icons" end, ToggleLayerOn=painted, ToggleLayerOff=painted}
		shared.Options = {GetAudioOption=function() return 73 end, SetAudioOption=function() mixer = mixer + 1 end}
		local switch, close = shared.PlayerManager.SetLocalPlayerAndObserver, shared.DiplomacyManager.CloseSession
		shared.PlayerManager.SetLocalPlayerAndObserver = function(id) switches = switches + 1; switch(id) end
		h.hooks.CivvisSoloSettle[#h.hooks.CivvisSoloSettle + 1] = function(pid)
			assert(h.core and pid == 1 and h.slot[1] == 3 and #h.closed == settled); settled = settled + 1
		end
		shared.DiplomacyManager.CloseSession = function(id)
			if id ~= 77 then assert(h.slot[1] == (mode == "deaf" and 3 or 1), "let go in the update that closes the talk") end
			-- Civ VI goes on with a unit's old walk as the turn ends, if it has moves left.
			if h.slot[1] == 1 then assert(h.finished >= 2, "let go with a unit still able to walk") end
			if mode == "refused" or mode == "endless" or ((mode == "late" or mode == "slowEnd") and not open.quietOver) then
				h.closed[#h.closed + 1] = id
				for k, v in pairs(h.sessions) do if v == id then h.sessions[k] = nil end end
			else close(id) end
		end
		-- Civ VI has crashed on a look at a session while its core worked or just after a close.
		local find = shared.DiplomacyManager.FindOpenSessionID
		shared.DiplomacyManager.FindOpenSessionID = function(a, b)
			local now = h.X.CivvisSoloOpen
			if type(now) == "table" and now.quiet and now.quiet ~= "loud" and now.quietFor < 1 then
				assert(now.quiet ~= "closed" and not h.busy and not h.processing, "a look at the wrong moment")
			end
			return find(a, b)
		end
		if mode == "deaf" then h.shared.DiplomacyManager.RequestSession = function(a, b) h.talks[#h.talks + 1] = a .. ">" .. b end end
		-- An Embassy for another rival does not arrive either way, so it asks for no switch.
		if mode == "mission" then h.agent.CivvisSolo.act(3, "SET_EMBASSY", "DIPLOACTION_RESIDENT_EMBASSY"); assert(#open.missions == 1 and not open.words) end
		if mode == "words" then open.words = { function() h.spoke = h.localPlayer end } end
		-- Two rivals left: the only other one is marked for the turn after.
		if mode == "two" then for id = 3, 5 do h.slot[id], h.human[id] = 3, true end end
		-- In a duel the rival has only itself to talk to.
		if mode == "alone" then shared.PlayerManager.GetAliveMajorIDs = function() return { 0, 1 } end end
		if mode == "talking" then for id = 2, 5 do h.sessions[id .. ">1"] = 77 end end
		if mode == "early" then h.changing = true end
		if mode == "quiet" then
			local ask = shared.DiplomacyManager.RequestSession
			shared.DiplomacyManager.RequestSession = function(...) ask(...); h.busy = .035 end
		end
		-- Civ VI's own AI would spend the title, or place the Governor.
		if mode == "title" then h.titles = 3 end
		if mode == "idle" or mode == "society" or mode == "societyString" then h.idle = true end
		local seat = shared.Players[1]
		-- The core puts an appointed Governor into its city a few frames after the turn's last look.
		local looks = 0
		if mode == "placing" or mode == "placingLate" then
			local governors = seat:GetGovernors()
			seat.GetGovernors = function() return governors end
			local _, list = governors:GetGovernorList()
			governors.GetGovernorList = function() return true, list end
			local placed = list[1].GetAssignedCity
			list[1].GetAssignedCity = function()
				if open.close == "agent" then looks = looks + 1 end
				return looks > 3 and placed() or nil
			end
		end
		if mode == "standard" or mode == "unknown" then
			seat.GetGovernors = nil
			if mode == "standard" then shared.GameInfo.Governors = nil end
		elseif mode == "societyString" then
			local governors = seat:GetGovernors()
			seat.GetGovernors = function() return governors end
			local _, list = governors:GetGovernorList()
			governors.GetGovernorList = function() return true, list end
			list[1].GetType = function() return "GOVERNOR_OWLS_OF_MINERVA" end
		elseif mode == "neutralized" or mode == "spentOut" or mode == "promotable" or mode == "appointable" or mode == "missingRow" then
			local governors = seat:GetGovernors()
			seat.GetGovernors = function() return governors end
			local _, list = governors:GetGovernorList()
			governors.GetGovernorList = function() return true, list end
			if mode == "neutralized" then
				h.idle = true
				list[1].GetNeutralizedTurns = function() return 3 end
			elseif mode == "missingRow" then
				h.titles = 3
				shared.GameInfo.Governors[4] = nil
				governors.CanAppoint = function() return false end
			else
				h.titles = 3
				shared.GameInfo.Governors[4] = { Hash = 401 }
				governors.CanAppoint = function() return mode == "appointable" end
				governors.CanPromoteGovernor = function(_, hash) assert(hash == 401); return mode == "promotable" end
			end
		elseif mode == "drag" then
			local x = 0
			shared.UI.GetMapLookAtWorldTarget = function() x = x + 1; return x, 34 end
			shared.UI.GetPlotCoordFromWorld = function() return 11, 3 end
			h.frame(.01); h.frame(.01)
			if embedded then assert(open.panning, "moving board gets shorter reads") end
		end
		-- A talk with a rival it knows comes first.
		if mode == "met" then h.strangers = { [3] = true, [4] = true } end
		h.agent.UI.RequestAction("end")
		local spent = 0
		-- A PC short of memory: the core is busy when the turn may end, the next frame takes over a second, and the one after it is still busy.
		local slow, idle = mode == "hiccup" and 0, shared.UI.IsGameCoreBusy
		-- The core is busy for a quarter of a second first, and the Governor comes only after that.
		if mode == "placingLate" then shared.UI.IsGameCoreBusy = function() return open.close == "agent" and (open.rest or 0) < .25 or idle() end end
		if slow then shared.UI.IsGameCoreBusy = function() return open.close == "agent" and slow < 2 or idle() end end
		-- After a battle the core works for over a second, and its news takes a moment more.
		-- News that never clears, or a core that never rests, still gets End Turn in the end.
		local worked, news = 0, shared.UI.IsProcessingMessages
		if mode == "battle" or mode == "stuck" then
			shared.UI.IsGameCoreBusy = function() return open.close == "agent" and not open.presses and (mode == "stuck" or worked < 1.4) or idle() end
		end
		if mode == "battle" or mode == "pending" then
			shared.UI.IsProcessingMessages = function() return open.close == "agent" and not open.presses and (mode == "pending" or worked < 1.7) or news() end
		end
		-- On a slow computer the core is at work for over a second once the talk is closed.
		local since, longest = 0, mode == "endless" and 99 or 1.6
		if mode == "slowEnd" or mode == "endless" then
			shared.UI.IsGameCoreBusy = function() return open.quiet ~= nil and since > 0 and since < longest and not open.presses or idle() end
		end
		for _ = 1, mode == "endless" and 500 or 300 do
			local dt = .01
			worked = worked + dt
			if open.quiet == "closed" or since > 0 then since = since + dt end
			if mode == "slowEnd" and since >= longest then open.quietOver, h.over = true, true end
			if slow and open.rest and slow < 2 then slow = slow + 1; dt = slow == 1 and 1.2 or .01 end
			h.frame(dt); spent = spent + dt
			-- The game ends the turn all the same, once it has been given up on.
			if mode == "late" and open.quiet == "loud" and not open.quietOver then open.quietOver, h.over = true, true end
			if mode == "quiet" and h.slot[2] == 3 then h.human[2] = true end
			if h.over or open.prepared then break end
		end
		-- The timer before a switch does not hold it up.
		if embedded and mode == "quiet" then assert(spent < .1, spent) end
		if embedded and mode == "drag" then assert(spent < .25, "no camera wait without a switch: " .. spent) end
		local function again(turn, moved)
			h.turn, h.localPlayer = turn, 0
			h.close(2); h.toFirst(); h.agent.UI.RequestAction("end")
			local now = h.X.CivvisSoloOpen
			for _ = 1, 60 do
				h.frame(.05)
				if h.over or now.prepared then break end
			end
			if not h.over then
				h.localPlayer = 1; fire(h.hooks.changed, 1); h.localPlayer = 0; fire(h.hooks.changed, 0)
			end
			assert(h.over)
			if moved then h.post = (h.post or 7) + 1 end
			h.close(1); h.open(2)
			return now.presses == nil
		end
		if mode == "slowEnd" then
			assert(h.over and switches == 0 and #h.sent == 0 and not open.presses and spent > 1.6 and spent < 1.8, "waited for the core: " .. spent)
			assert(open.quiet == "closed" and h.slot[1] == 1 and mixer == 0 and repaints == 0 and not h.cover, "and nothing was seen or heard of it")
			h.close(1); h.open(2)
			assert(again(6) and #h.talks == 2, "its next turn ends the same way")
		elseif mode == "late" then
			assert(h.over and switches == 0 and #h.sent == 0 and not open.presses and spent > 1, "it ended by itself")
			h.close(1); h.open(2)
			assert(again(6) and again(7) and #h.talks == 3, "a slow game costs the rival no switch")
		elseif mode == "quiet" or mode == "two" or mode == "alone" or mode == "met" or mode == "society" or mode == "societyString" or mode == "mission"
				or mode == "standard" or mode == "neutralized" or mode == "spentOut" or mode == "drag" or mode == "placing" or mode == "placingLate" or mode == "hiccup" or mode == "battle" then
			assert(h.over and switches == 0 and #h.sent == 0 and not open.presses, "no switch: " .. mode)
			if mode == "placing" or mode == "placingLate" then assert(looks > 3, "asked again after the Governor arrived") end
			if mode == "hiccup" then assert(spent > 1.2, "the long frame came before the end") end
			if mode == "battle" then assert(spent > 1.7 and spent < 1.9, "it ended as soon as the core had rested: " .. spent) end
			assert(repaints == 0 and mixer == 0 and not h.cover and not h.X.CivvisSoloViewer,
				"quiet handoff disturbed the HUD, resources, yields or mixer: " .. mode)
			assert(settled == 1 and #h.closed == 1 and h.talks[1] == (mode == "two" and "1>2" or mode == "alone" and "1>1" or mode == "met" and "1>5" or "1>3") .. " MAKE_DEAL" and #h.talks == 1)
			assert(h.slot[2] == 3 and h.localPlayer == 0 and h.observer ~= 1, "the seat after it is ready")
			h.close(1); h.open(2)
			assert(h.slot[1] == 1 and h.X.CivvisSoloOpen ~= open)
			-- Civ VI moving a Governor meanwhile does not bring the switch back.
			if mode == "quiet" then assert(again(6, true) and again(7, true) and again(8) and #h.talks == 4) end
		else
			assert(open.paired and open.presses == 1 and switches == 2 and h.slot[1] == 3, "End Turn as before: " .. mode)
			assert(#h.talks == ((mode == "deaf" or mode == "refused" or mode == "endless") and 1 or 0), mode)
			if mode == "endless" then assert(spent > 3 and spent < 4, "a core that never rests does not hold the end: " .. spent) end
			if mode == "words" then assert(h.spoke == 1) end
			if mode == "pending" then assert(spent < 1, "a message that stays pending costs no longer wait: " .. spent) end
			if mode == "stuck" then assert(spent > 2 and spent < 2.5, "a core that never rests does not hold the turn: " .. spent) end
			h.changing = nil
			h.localPlayer = 1; fire(h.hooks.changed, 1)
			h.localPlayer = 0; fire(h.hooks.changed, 0)
			assert(h.over and #h.sent == 1 and h.sent[1].as == 1, mode)
			-- What kept the turn can last, so it does not cost a second every round.
			if mode == "refused" then
				h.close(1); h.open(2)
				assert(not again(6) and not again(7) and #h.talks == 1)
			end
		end
	end
end

-- On Mac, returning the person to the map also changed the departing
-- local player's slot to SS_COMPUTER. Its turn was still active. The
-- game ran its own tactical pass before the interface could end it.
for _, embedded in ipairs({true, false}) do
	for _, mode in ipairs({"changed", "unchanged", "gone", "offer", "session"}) do
		local settings = embedded and {embedded=true, lineup="site"} or {app=true, age=1, lineup="mixed"}
		settings.changes = true
		local h = game(0, settings)
		fire(h.hooks.loaded); h.toFirst()
		local open = h.X.CivvisSoloOpen
		local shared, restored, switches = h.shared, 0, 0
		local switch, tell = shared.PlayerManager.SetLocalPlayerAndObserver, shared.Network.BroadcastPlayerInfo
		shared.PlayerManager.SetLocalPlayerAndObserver = function(id)
			assert(h.core)
			switches = switches + 1
			switch(id)
			if id ~= 0 or mode == "unchanged" then return end
			h.human[1], h.slot[1] = false, 1
			if mode == "gone" then h.close(1) end
			if mode == "offer" then h.pending = "0>1" end
			if mode == "session" then h.sessions["1>0"] = 87 end
		end
		shared.Network.BroadcastPlayerInfo = function(id)
			if id == 1 and h.slot[1] == 3 then
				assert(h.core and h.localPlayer == 0 and h.observer == 0)
				restored, h.human[1] = restored + 1, true
			end
			tell(id)
		end
		h.agent.UI.RequestAction("end")
		for _ = 1, 15 do h.frame(.05); if open.prepared then break end end
		assert(open.paired and switches == 2 and h.observer == 0 and #h.sent == 0, mode)
		assert(restored == (mode == "changed" and 1 or 0), "slot after paired switch: " .. mode)
		if mode == "changed" or mode == "unchanged" then
			assert(h.human[1] and h.slot[1] == 3)
			h.localPlayer = 1; fire(h.hooks.changed, 1)
			h.localPlayer = 0; fire(h.hooks.changed, 0)
			assert(h.over and #h.sent == 1 and h.sent[1].as == 1 and h.slot[1] == 3)
			h.close(1); h.open(2)
			assert(h.slot[1] == 1 and h.slot[0] == 3 and h.observer == 0)
		else assert(h.slot[1] == 1) end
	end
end

-- The End Turn button never says whose turn it is, not even between two frames: a screen reader speaks it at once.
do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	local function control()
		local c = {}
		function c:SetText(text) self.text = text end
		function c:GetText() return self.text end
		function c:SetToolTipString(text) self.tip = text end
		function c:GetToolTipString() return self.tip end
		return c
	end
	local text, button, playing, named = control(), control(), {}, 0
	h.hudControls = {["/InGame/ActionPanel/EndTurnText"]=text, ["/InGame/ActionPanel/EndTurnButton"]=button}
	local env = setmetatable({ContextPtr={GetID=function() return "ActionPanel" end}, ExposedMembers=h.X,
		LuaEvents={CivvisSoloPlaying=event(playing)}}, {__index=_G})
	local name = "ToolTipLoader_CivvisProduction.lua"
	run(name, env); run(name, env)
	function env.SetEndTurnWaiting()
		named = named + 1
		text:SetText("WAITING FOR JOHN CURTIN"); button:SetToolTipString("(John Curtin)")
	end
	fire(h.hooks.loaded); fire(playing); fire(playing)
	h.toFirst()
	assert(h.X.CivvisSoloOpen)
	env.SetEndTurnWaiting()
	assert(named == 1 and text.text == "LOC_ACTION_PANEL_PLEASE_WAIT" and button.tip == "LOC_ACTION_PANEL_PLEASE_WAIT_TOOLTIP")
	-- In a game this script no longer runs the panel's words stand.
	local mark = h.X.CivvisSoloMark
	h.X.CivvisSoloMark = function() end
	env.SetEndTurnWaiting()
	assert(button.tip == "(John Curtin)")
	h.X.CivvisSoloMark = mark
end

-- The slot table can be a network message ahead of the game core.
-- The restored seat stays human until deactivation. Its release needs
-- to reach gameplay by the next turn, when the close is recorded.
for _, mode in ipairs({"normal", "lost", "repeated", "other", "refused", "stale", "late", "borrowed"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	fire(h.hooks.loaded); h.toFirst()
	local open = h.X.CivvisSoloOpen
	local switch = h.shared.PlayerManager.SetLocalPlayerAndObserver
	h.shared.PlayerManager.SetLocalPlayerAndObserver = function(id)
		switch(id)
		if id == 0 then h.human[1], h.slot[1] = false, 1 end
	end
	local requests = {}
	h.shared.Network.BroadcastPlayerInfo = function(id)
		if id == 1 then requests[#requests + 1] = h.slot[id] end
	end
	h.agent.UI.RequestAction("end")
	for _ = 1, 12 do h.frame(.05); if open.prepared then break end end
	assert(open.paired and h.slot[1] == 3 and #requests == 1)
	h.human[1] = true
	h.localPlayer = 1; fire(h.hooks.changed, 1)
	h.localPlayer = 0; fire(h.hooks.changed, 0)
	if mode == "other" then fire(h.hooks.deactivated, 3) end
	if mode == "refused" then fire(h.hooks.deactivated, 1) end
	assert(h.slot[1] == 3 and #requests == 1, mode)
	if mode == "lost" or mode == "stale" or mode == "borrowed" then
		h.active = nil
		if mode == "borrowed" then
			open.borrowed = true
			fire(h.hooks.deactivated, 1)
			open.borrowed = nil
		elseif mode == "stale" then
			local old = h.X.CivvisSoloMark
			h.X.CivvisSoloMark = function() error("old context changed another game's slot") end
			fire(h.hooks.deactivated, 1)
			h.X.CivvisSoloMark = old
		end
		assert(h.slot[1] == 3 and #requests == 1)
	else
		h.close(1)
		if mode == "repeated" then fire(h.hooks.deactivated, 1) end
		assert(h.slot[1] == 1 and #requests == 2, "late slot release: " .. mode)
		if mode ~= "late" then h.human[1] = false end
	end
	h.open(2)
	assert(h.X.CivvisSoloOpen ~= open and h.slot[1] == 1 and #requests == (mode == "late" and 3 or 2), mode)
	assert(requests[1] == 3 and requests[2] == 1 and (mode ~= "late" or requests[3] == 1), mode)
	assert(h.slot[0] == 3 and h.slot[3] == 1 and h.localPlayer == 0 and h.observer == 0)
end

-- The last seat has no slot change to separate its last order from
-- End Turn. On turn 214 the UI said idle before eight movement updates.
for _, busy in ipairs({false, "brief", "stuck"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	fire(h.hooks.loaded); h.toFirst()
	h.X.CivvisSoloAfter = function() end
	local open = h.X.CivvisSoloOpen
	h.agent.UI.RequestAction("end")
	h.frame(.05)
	assert(open.marked == false and not open.asked and not open.prepared)
	for _ = 1, 8 do
		h.frame(.015)
		assert(not open.asked and not open.prepared, "switch queued with the last move")
	end
	h.processing = busy ~= false
	h.frame(.05)
	if busy then
		assert(not open.prepared)
		h.processing = busy == "stuck"
		for _ = 1, 4 do h.frame(.05) end
	end
	assert(open.prepared and open.presses == 1 and #h.sent == 0)
end
-- With Quick Movement off, turn 215 still had three seconds of playback
-- after the final order. UnitMoveComplete and publishing are both too early.
for _, mode in ipairs({"move", "combat", "both", "lost", "other", "settled"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	fire(h.hooks.loaded); h.toFirst()
	if mode == "move" then h.X.CivvisSoloAfter = function() end end
	local open = h.X.CivvisSoloOpen
	if mode ~= "combat" then
		fire(h.hooks.moved, mode == "other" and 2 or 1, 12, 78, 40, true)
		fire(h.hooks.move, 1, 12, 78, 40)
	end
	if mode == "settled" then fire(h.hooks.playback) end
	if mode == "combat" or mode == "both" then fire(h.hooks.attack, {}) end
	h.agent.UI.RequestAction("end")
	if mode ~= "other" and mode ~= "settled" then
		for _ = 1, 32 do
			h.frame(.1)
			fire(h.hooks.published)
			assert(not open.asked and not open.prepared and not open.presses, mode)
			assert(h.X.CivvisSoloViewer == nil and h.localPlayer == 0 and #h.sent == 0)
		end
		if mode == "lost" then
			for _ = 1, 24 do h.frame(.1); if open.prepared then break end end
		else
			fire(h.hooks.playback)
			if mode ~= "move" then
				h.frame(.1)
				assert(not open.presses)
				fire(h.hooks.done)
			end
		end
	end
	for _ = 1, 6 do if open.prepared then break end; h.frame(.05) end
	assert(open.paired and open.prepared and open.presses == 1, mode)
end
-- Lost, rejected, delayed and obsolete callbacks cannot strand a seat
-- or close the person's turn. A client with no event uses privacy above.
for _, mode in ipairs({"lost", "split", "early", "already", "reload", "inactive", "changing"}) do
	local set = { embedded = true, lineup = "site", changes = true }
	local h = game(0, set)
	fire(h.hooks.loaded); h.toFirst()
	h.agent.UI.RequestAction("end")
	local open = h.X.CivvisSoloOpen
	for _ = 1, 12 do h.frame(.05); if open.prepared then break end end
	assert(open.paired and open.prepared and #h.sent == 0)
	if mode == "reload" then game(0, set, h.X) end
	if mode == "inactive" then h.active = 0 end
	if mode == "changing" then h.changing = true end
	if mode == "already" then h.over = true end
	fire(h.hooks.changed, 1) -- stale player ID, still local to the person
	assert(#h.sent == 0)
	if mode ~= "lost" then
		h.localPlayer = 1
		if mode == "reload" then
			fire(h.hooks.published)
			assert(not h.alpha and not h.input(nil, 65))
		end
		if mode == "early" then
			fire(h.hooks.published)
			for _ = 1, 31 do h.frame(.1) end
			assert(open.presses == 1 and open.paired and #h.sent == 0 and h.alpha == 0)
		end
		fire(h.hooks.changed, 1)
		if mode == "split" then
			h.frame(.05)
			assert(h.alpha == 0 and h.input(nil, 65) and h.X.CivvisSoloViewer == 0)
		end
		h.localPlayer = 0
		fire(h.hooks.changed, 0)
	end
	if mode == "lost" then
		for _ = 1, 20 do h.frame(.1); if h.over then break end end
		assert(h.over and #h.sent == 1 and open.borrowed and h.alpha == 0, mode)
		for _, request in ipairs(h.sent) do assert(request.as == 1) end
	elseif mode == "split" or mode == "early" then
		assert(#h.sent == 1 and h.over and h.alpha == .7)
	else
		assert(#h.sent == 0, mode)
	end
end

-- A Clans save on turn 17 still reported the person's End Turn on
-- the first local change. Only a flag we saw before the switch can
-- belong to the person. The rival must also be ready to end normally.
for _, mode in ipairs({"carried", "new", "auto", "busy", "processing", "blocked", "disabled",
		"unconfirmed", "deal", "observer", "missing", "error", "later", "second", "clear"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	local ui = h.shared.UI
	local request, forced = ui.RequestAction
	ui.RequestAction = function(action, options)
		forced = options and options.REASON
		request(action, options)
	end
	ui.HasSentTurnComplete = function()
		if h.localPlayer == 0 then return mode ~= "new" end
		return h.over or mode ~= "clear"
	end
	ui.CanEndTurn = function() return mode ~= "disabled" end
	h.shared.EndTurnBlockingTypes = {NO_ENDTURN_BLOCKING = 0}
	h.shared.NotificationManager = {GetFirstEndTurnBlocking = function(id)
		assert(id == h.localPlayer and (id == 1 or mode == "second"))
		if mode == "error" then error("no notification system") end
		return mode == "blocked" and 5 or 0
	end}
	h.shared.UserConfiguration = {IsAutoEndTurn = function() return mode == "auto" end}
	if mode == "missing" then ui.CanEndTurn = nil end
	fire(h.hooks.loaded); h.toFirst()
	local open = h.X.CivvisSoloOpen
	-- Rivals before this one ended without a switch, so the flag is still the person's.
	if mode == "later" then
		local after = h.X.CivvisSoloAfter
		h.X.CivvisSoloAfter = function(id) return after(id) ~= open.seat and after(id) or nil end
	end
	if mode == "deal" then open.words = {function() h.spoken = true end} end
	h.agent.UI.RequestAction("end")
	h.frame(.01)
	if mode ~= "unconfirmed" then h.human[2] = true end
	for _ = 1, 22 do h.frame(.01); if open.prepared then break end end
	assert(open.prepared and open.paired and open.presses == 1 and #h.sent == 0, mode)
	assert((open.markConfirmed == true) == (mode ~= "unconfirmed"), mode)
	if mode == "deal" then assert(h.spoken) end
	h.localPlayer, h.observer = 1, mode == "observer" and 0 or 1
	if mode == "busy" then h.busy = .2 end
	h.processing = mode == "processing"
	fire(h.hooks.changed, 1); fire(h.hooks.changed, 1)
	h.localPlayer, h.observer = 0, 0
	fire(h.hooks.changed, 0)
	if mode == "carried" or mode == "later" or mode == "second" or mode == "clear" then
		assert(#h.sent == 1 and h.sent[1].as == 1 and h.over, mode)
		assert((forced == "UserForced") == (mode == "clear"), mode)
	else
		assert(#h.sent == 0, mode)
	end
	assert(h.alpha == .7 and not h.cover and h.X.CivvisSoloHandoff == nil, mode)
	-- That switch cleared the person's flag. One seen later in the round is not theirs.
	if mode == "second" then
		h.close(1); h.open(2)
		local now = h.X.CivvisSoloOpen
		assert(now ~= open and now.seat == 2 and now.turn == open.turn)
		h.X.CivvisSoloClose(2, "agent")
		h.frame(.01); h.human[3] = true
		for _ = 1, 22 do h.frame(.01); if now.prepared then break end end
		assert(now.prepared and now.paired and now.presses == 1 and now.markConfirmed)
		h.localPlayer, h.observer = 2, 2
		fire(h.hooks.changed, 2)
		h.localPlayer, h.observer = 0, 0
		fire(h.hooks.changed, 0)
		assert(#h.sent == 1 and not now.personSent, "a rival's own flag was overridden")
	end
end

-- A rejected request can still have a complete, protected round trip.
-- Give it one quiet retry. A second refusal or a missing return must
-- still use the covered path, even if stale events arrive later.
for _, mode in ipairs({"refused", "twice", "missing", "observer", "early"}) do
	local h = game(mode == "twice" and 2 or mode == "early" and 0 or 1,
		{embedded=true, lineup="site", changes=true})
	local writes = 0
	h.shared.Options = {
		GetAudioOption = function() return 80 end,
		SetAudioOption = function() writes = writes + 1 end,
	}
	fire(h.hooks.loaded); h.toFirst()
	local open = h.X.CivvisSoloOpen
	h.agent.UI.RequestAction("end")
	local function wait(press)
		for _ = 1, 24 do
			h.frame(.1)
			assert(h.alpha ~= 0 and not h.cover and writes == 0, mode)
			if open.presses == press then break end
		end
		assert(open.prepared and open.paired and not open.borrowed and open.presses == press, mode)
		assert(h.localPlayer == 0 and h.observer == 0)
	end
	local function publish()
		h.localPlayer = 1
		fire(h.hooks.changed, 1); fire(h.hooks.changed, 1)
		assert(h.alpha == 0 and h.input(nil, 65))
		h.localPlayer = 0
		fire(h.hooks.changed, 0)
		assert(h.alpha == .7 and writes == 0 and h.X.CivvisSoloHandoff == nil)
	end
	wait(1)
	h.changing = mode == "early"
	publish()
	h.changing = nil
	assert(not h.over and #h.sent == (mode == "early" and 0 or 1))
	if mode == "observer" then
		h.observer = 4
	else
		wait(2)
		if mode ~= "missing" then publish() end
	end
	if mode == "twice" or mode == "missing" or mode == "observer" then
		for _ = 1, 24 do h.frame(.1); if h.over then break end end
		assert(open.borrowed and h.alpha == 0 and writes >= 3, mode)
	else
		assert(not open.borrowed and h.alpha == .7 and writes == 0, mode)
	end
	assert(h.over and #h.sent == (mode == "twice" and 3 or mode == "early" and 1 or 2), mode)
	for _, request in ipairs(h.sent) do assert(request.as == 1) end
end

-- On Huge t213 the paired operation sent a diplomatic message. Three
-- draws passed before the UI heard either change. End Turn was already
-- unavailable. A 433 ms draw covered the person after the return, and
-- the turn finished without a second press. Replay those actual deltas.
for _, mode in ipairs({"closing", "gone", "delayed", "pending", "active", "settling", "stuck", "processing", "late return"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	local writes, spoken = 0, 0
	h.shared.Options = {
		GetAudioOption = function() return 70 end,
		SetAudioOption = function() writes = writes + 1 end,
	}
	fire(h.hooks.loaded); h.toFirst()
	local open = h.X.CivvisSoloOpen
	open.words = {function() spoken = spoken + 1 end}
	h.agent.UI.RequestAction("end")
	for _ = 1, 12 do h.frame(.05); if open.prepared then break end end
	assert(open.paired and open.prepared and spoken == 1)
	for _, dt in ipairs({.114, .164, .116}) do h.frame(dt) end
	if mode == "late return" then
		-- The Windows trace outlasted the callback wait. Publish the
		-- diplomatic return after it, before press takes over.
		h.frame(.05); h.frame(.05)
		assert(not open.prepared and open.paired and h.X.CivvisSoloHandoff == open)
	end
	h.changing = true
	h.localPlayer = 1
	fire(h.hooks.changed, 1)
	h.localPlayer = 0
	fire(h.hooks.changed, 0)
	assert(open.returned == h.X.CivvisSoloMark and not open.submitted and #h.sent == 0)
	if mode == "gone" then h.close(1) end
	h.frame(.119)
	if mode == "delayed" or mode == "pending" then h.close(1) end
	if mode == "active" or mode == "late return" then h.changing = false end
	h.frame(.433)
	assert(writes == 0 and h.alpha == .7 and not h.cover and open.presses == 1, mode)
	if mode == "settling" or mode == "stuck" or mode == "processing" then
		if mode == "processing" then h.processing, h.changing = true, false end
		for _ = 1, 9 do h.frame(.12) end
		assert(open.presses == 1 and h.alpha == .7 and writes == 0, mode)
		h.processing = false
	end
	if mode == "stuck" then
		-- The game may need a held switch to complete the change.
		for _ = 1, 60 do h.frame(.1); if open.borrowed then break end end
		assert(open.borrowed and h.alpha == 0 and writes >= 3)
	elseif mode == "active" or mode == "settling" or mode == "processing" or mode == "late return" then
		h.changing = false
		-- An incomplete change can recover. Give it its normal quiet retry.
		for _ = 1, 15 do h.frame(.1); if open.presses == 2 then break end end
		assert(open.paired and open.presses == 2 and writes == 0 and spoken == 1)
		h.localPlayer = 1; fire(h.hooks.changed, 1)
		h.localPlayer = 0; fire(h.hooks.changed, 0)
		assert(h.over and #h.sent == 1 and h.sent[1].as == 1)
	else
		if mode == "closing" then h.close(1) end
		for _ = 1, 10 do h.frame(.15) end
		assert(h.X.CivvisSoloOpen == open and h.slot[1] == 3, mode)
		if mode == "pending" then
			-- A lost activation still has a bounded cleanup path.
			for _ = 1, 80 do h.frame(.1) end
		else h.open(2) end
		assert(h.X.CivvisSoloOpen ~= open and h.slot[1] ~= 3, mode)
		assert(writes == 0 and h.alpha == .7 and open.presses == 1 and #h.sent == 0, mode)
	end
end

-- The final camera target is already right while the map still slides
-- under it. Do not jump straight to that target in the middle of a glide.
local function glide(mode)
	local h = game(0, {embedded=true, lineup="site", changes=true})
	local ui = h.shared.UI
	local px, zoom, calls = 364, .51, 0
	ui.GetMapZoom = function() return zoom end
	ui.GetWorldFromNormalizedScreenPos_NoWrap = function()
		if mode == "unavailable" then error("no projection") end
		return px, 274
	end
	ui.LookAtPosition = function(x,y,now)
		assert(x == 117 and y == 34 and now and h.localPlayer == 0)
		calls = calls + 1
	end
	fire(h.hooks.loaded); h.toFirst(); h.frame(.05)
	h.agent.UI.RequestAction("end")
	local open = h.X.CivvisSoloOpen
	if mode == "timeout" then open.close = "timeout" end
	for i = 1, 25 do
		if mode == "pan" or mode == "timeout" or (mode == "glide" and i < 8) then px = px + 5 end
		if mode == "zoom" and i < 8 then zoom = zoom - .01 end
		if mode == "jitter" then px = px - .002 end
		h.frame(.05)
		if open.prepared then
			assert(open.paired and open.presses == 1 and calls == 0)
			h.localPlayer = 1; fire(h.hooks.changed, 1)
			h.localPlayer = 0; fire(h.hooks.changed, 0)
			assert(calls == 1, mode)
			return i
		end
	end
	error("pan blocked turn end")
end
do
	local still = glide("still")
	assert(glide("glide") == 8, "wait until the projected map stops")
	assert(glide("zoom") == 8, "wait through zoom")
	assert(glide("pan") == still + 14, "a continuous drag gets a bounded wait")
	for _,mode in ipairs({"jitter", "unavailable", "timeout"}) do
		assert(glide(mode) == still, mode)
	end
end

-- The native camera queues a trip to the capital during a paired
-- return. Reassert the last world target even if it still looks right.
for _, mode in ipairs({"still", "moved", "split", "follow", "attack", "advanced", "menu", "city", "observer", "reload", "missing"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	local ui = h.shared.UI
	local x, y, calls = 117.25, 34.75, {}
	ui.GetMapLookAtWorldTarget = function() return x, y end
	ui.GetPlotCoordFromWorld = function() return 11, 3 end
	if mode ~= "missing" then
		ui.LookAtPosition = function(a,b,now) calls[#calls + 1] = {a,b,h.localPlayer,now} end
	end
	h.shared.Options = {GetUserOption=function() return 1 end}
	h.shared.UserConfiguration = {IsQuickMovement=function() return false end, IsQuickCombat=function() return false end}
	h.shared.PlayersVisibility = {[0]={IsVisible=function() return true end, IsUnitVisible=function() return true end}}
	h.shared.UnitManager.GetUnit = function() return {GetX=function() return 8 end, GetY=function() return 5 end} end
	fire(h.hooks.loaded); h.toFirst()
	h.agent.UI.RequestAction("end")
	local open = h.X.CivvisSoloOpen
	for _ = 1, 12 do h.frame(.05); if open.prepared then break end end
	assert(open.prepared and open.paired)
	h.localPlayer = 1
	fire(h.hooks.changed, 1)
	assert(#calls == 0)
	if mode == "moved" then x, y = 230, 10 end
	if mode == "split" then h.processing = true; h.frame(.05); h.processing = false end
	if mode == "follow" then
		fire(h.hooks.move, 1, 42, 8, 5)
		assert(h.camera and h.camera[1] == 8)
	end
	if mode == "attack" then
		fire(h.hooks.attack, {{playerID=1}, {playerID=0}, x=6, y=5})
		assert(h.camera and h.camera[1] == 6)
	end
	if mode == "city" then ui.GetHeadSelectedCity = function() return {GetID=function() return 9 end} end end
	if mode == "advanced" then h.close(1); h.open(2) end
	if mode == "menu" then h.menu = {IsHidden=function() return false end} end
	if mode == "observer" then h.observer = 2 end
	if mode == "reload" then h.X.CivvisSoloMark = function() end end
	h.localPlayer = 0
	fire(h.hooks.changed, 0)
	x, y = 87, 22
	fire(h.hooks.camera); fire(h.hooks.changed, 0)
	if mode == "still" or mode == "moved" or mode == "split" or mode == "advanced" then
		assert(#calls == 1 and calls[1][1] == 117.25 and calls[1][2] == 34.75 and calls[1][3] == 0
			and calls[1][4] == true, "preserve the first draw and exact target: " .. mode)
	else
		assert(#calls == 0, mode)
	end
end

-- Inspecting a city while waiting should survive the stock UI's
-- DeselectAllCities on both changes. Re-read the city on the return.
for _, mode in ipairs({"own", "changed", "closed", "foreign", "lost", "captured", "unit", "city", "menu", "talk", "lens", "error"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	fire(h.hooks.loaded); h.toFirst()
	local ui = h.shared.UI
	local function city(id, owner)
		return {GetID=function() return id end, GetOwner=function() return owner end}
	end
	local current, selected = city(8, mode == "foreign" and 1 or 0)
	ui.GetHeadSelectedCity = function() return current end
	ui.GetHeadSelectedUnit = function() return mode == "unit" and {} or nil end
	ui.GetInterfaceMode = function() return "selection" end
	h.shared.CityManager = {GetCity = function(person, id)
		if person == 0 and mode ~= "lost" then return city(id, mode == "captured" and 2 or 0) end
	end}
	ui.SelectCity = function(c, center)
		if mode == "error" then error("lost selection") end
		selected = {c:GetID(), center, h.localPlayer}
	end
	h.agent.UI.RequestAction("end")
	local open = h.X.CivvisSoloOpen
	for _ = 1, 12 do h.frame(.05); if open.prepared then break end end
	assert(open.prepared and open.paired)
	if mode == "closed" or mode == "changed" then
		current = mode == "changed" and city(9, 0) or nil
		h.frame(.05)
	end
	current, h.localPlayer = nil, 1
	fire(h.hooks.changed, 1)
	assert(not selected)
	if mode == "city" then current = city(10, 0) end
	if mode == "menu" then h.menu = {IsHidden=function() return false end} end
	if mode == "talk" then h.sessions["0:2"] = 1 end
	if mode == "lens" then ui.GetInterfaceMode = function() return "lens" end end
	h.localPlayer = 0
	fire(h.hooks.changed, 0)
	if mode == "own" or mode == "changed" then
		assert(selected and selected[1] == (mode == "own" and 8 or 9) and selected[2] == false and selected[3] == 0, mode)
		assert(h.X.CivvisSoloReselect == open)
		h.frame(.05)
		assert(not h.X.CivvisSoloReselect, "a missing event must not change the next click")
	else
		assert(not selected and not h.X.CivvisSoloReselect, mode)
	end
end

-- Selecting a unit during the wait is an inspection. The unit that
-- happened to be selected at End Turn is not. Let its normal dismissal run.
for _, mode in ipairs({"inspect", "old", "already", "changed", "closed", "captured", "dead", "dying", "gone",
		"settler", "faith", "great", "lens", "mode", "menu", "talk", "observer", "unit", "city", "error"}) do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	local ui, selected, current, city, returning = h.shared.UI
	local function unit(id)
		return {
			GetID=function() return id end,
			GetOwner=function() return (returning and mode == "captured") and 1 or 0 end,
			IsDead=function() return returning and mode == "dead" end,
			IsDelayedDeath=function() return returning and mode == "dying" end,
			GetUnitType=function() return 4 end,
			GetReligiousStrength=function() return mode == "faith" and 1 or 0 end,
			GetGreatPerson=function() return {IsGreatPerson=function() return mode == "great" end} end,
		}
	end
	h.shared.GameInfo = {Units={[4]={FoundCity=mode == "settler"}}}
	h.shared.UILens = {IsLensActive=function(lens) return lens == "Default" and mode ~= "lens" end,
		CreateLensLayerHash=function() return 1 end, IsLayerOn=function() return false end}
	ui.GetHeadSelectedCity = function() return city end
	ui.GetHeadSelectedUnit = function() return current end
	ui.GetInterfaceMode = function() return mode == "mode" and "move" or "selection" end
	h.shared.UnitManager.GetUnit = function(owner, id)
		if owner == 0 and mode ~= "gone" then return unit(id) end
	end
	ui.SelectUnit = function(u)
		if mode == "error" then error("selection unavailable") end
		selected, current = u:GetID(), u
	end
	fire(h.hooks.loaded)
	if mode == "old" or mode == "already" then current = unit(5) end
	h.toFirst()
	if mode == "already" then h.frame(.05) end
	if mode ~= "old" then current = unit(8) end
	h.agent.UI.RequestAction("end")
	local open = h.X.CivvisSoloOpen
	for _ = 1, 12 do h.frame(.05); if open.prepared then break end end
	assert(open.prepared and open.paired)
	if mode == "closed" or mode == "changed" then
		current = mode == "changed" and unit(9) or nil
		h.frame(.05)
	end
	current, h.localPlayer = nil, 1
	fire(h.hooks.changed, 1)
	assert(not selected)
	returning, h.localPlayer = true, 0
	if mode == "unit" then current = unit(10) end
	if mode == "city" then city = {GetID=function() return 10 end} end
	if mode == "menu" then h.menu = {IsHidden=function() return false end} end
	if mode == "talk" then h.sessions["0:2"] = 1 end
	if mode == "observer" then h.observer = 2 end
	fire(h.hooks.changed, 0)
	if mode == "inspect" or mode == "changed" or mode == "already" then
		assert(selected == (mode == "changed" and 9 or 8) and h.X.CivvisSoloReselect == open, mode)
		h.frame(.05)
		assert(not h.X.CivvisSoloReselect)
	else
		assert(not selected and not h.X.CivvisSoloReselect, mode)
	end
end

-- If gameplay already advanced and no UI change arrives, keep the
-- notification filter until playback drains, then discard it. The
-- person can still use the map throughout, without another End Turn.
do
	local h = game(0, {embedded=true, lineup="site", changes=true})
	fire(h.hooks.loaded); h.toFirst()
	h.agent.UI.RequestAction("end")
	for _ = 1, 12 do h.frame(.05); if h.X.CivvisSoloHandoff then break end end
	assert(h.X.CivvisSoloHandoff and h.X.CivvisSoloHandoff.presses == 1)
	h.close(1); h.open(2)
	h.processing = true
	for _ = 1, 12 do h.frame(.5) end
	assert(h.X.CivvisSoloViewer == 0 and (h.alpha or .7) == .7)
	h.processing = nil
	for _ = 1, 12 do h.frame(.5) end
	assert(not h.X.CivvisSoloHandoff and not h.X.CivvisSoloViewer and (h.alpha or .7) == .7)
	assert(not h.cover and #h.sent == 0 and h.active == 2)
end

-- Repeat selection of an inspected item skips its entrance only.
-- A real click on that same city or unit must still animate.
for _, kind in ipairs({"City", "Unit"}) do
	local playing, changed, calls = {}, {}, 0
	local state = {CivvisSoloMark=function() end}
	local hidden, production, current = false, false, 8
	local panel, unit = kind .. "Panel", kind == "Unit"
	local function finish() calls = calls + 1 end
	local env = setmetatable({
		ContextPtr={GetID=function() return panel end, IsHidden=function() return hidden end,
			LookUpControl=function() return {IsHidden=function() return not production end} end},
		Controls={[panel.."Alpha"]={SetToEnd=finish}, [panel.."Slide"]={SetToEnd=finish}},
		UI={["GetHeadSelected"..kind]=function()
			return current and {GetID=function() return current end, GetOwner=function() return 0 end}
		end},
		Game={GetLocalPlayer=function() return 0 end},
		LuaEvents={CivvisSoloPlaying=event(playing)}, Events={[kind.."SelectionChanged"]=event(changed)},
		ExposedMembers=state,
	}, {__index=_G})
	local name = "ToolTipLoader_CivvisProduction.lua"
	run(name, env); run(name, env)
	assert(#changed == 0)
	fire(playing); fire(playing)
	assert(#changed == 1)
	local function restoring()
		state.CivvisSoloReselect = {person=0, [unit and "inspectedUnit" or "inspected"]=8,
			returned=state.CivvisSoloMark, paired=true}
	end
	local function pick(id, owner) fire(changed, owner or 0, id, 0, 0, 0, true) end
	pick(8); assert(calls == 0)
	restoring(); fire(changed, 0, 8, 0, 0, 0, false)
	-- On the second handoff the game reported the previous unit
	-- before delivering the event for the actual head selection.
	if unit then pick(7) end
	pick(8)
	assert(calls == 2)
	if unit then
		-- On seat ten Civ VI sent the matching deselect/select pair
		-- twice before the first draw. The second restarted the slide.
		fire(changed, 0, 8, 0, 0, 0, false); pick(8)
		assert(calls == 4, "a second same-frame notification restarted the unit panel")
		state.CivvisSoloReselect = nil -- the next update, tested above
	else
		assert(not state.CivvisSoloReselect)
	end
	local expected = calls
	pick(8)
	assert(calls == expected, "a later click should animate")
	if not unit then
		restoring(); pick(9); pick(8)
		restoring(); production = true; pick(8); production = false
	end
	restoring(); pick(8, 1)
	restoring(); hidden = true; pick(8); hidden = false
	restoring(); current = 9; pick(8); current = 8
	restoring(); state.CivvisSoloMark = function() end; pick(8)
	restoring(); state.CivvisSoloReselect.paired = nil; pick(8)
	restoring(); env.Controls[panel.."Slide"] = nil; pick(8)
	assert(calls == expected, "do not skip other " .. kind .. " panel animations")
end

-- The stock minimap closes its menu on each local player change. A
-- search publishes close/open events too. Don't discard its results
-- or the text being typed just because a rival ended its turn.
do
	local function minimap(name, mode)
		local playing, published, state = {}, {}, {CivvisSoloMark={}}
		local id, observer = 0, 0
		local panel, button = {hidden=false}, {selected=mode ~= "unselected"}
		local changed, claims, focus, cleared = 0, 0, false, 0
		local search = name == "MapSearch"
		local controls = {}
		for _,box in ipairs({"MapSearchBox", "MapSearchFilterBox"}) do
			controls[box] = {
				HasFocus=function() return focus == box end,
				TakeFocus=function() focus=box; claims=claims+1 end,
			}
		end
		local target = search and mode ~= "unfocused" and (mode == "filter" and "MapSearchFilterBox" or "MapSearchBox")
		focus = target
		function button:IsSelected() return self.selected end
		function button:SetSelected(set) self.selected = set end
		function button:IsHidden() return mode == "blocked" end
		function panel:IsHidden() return self.hidden end
		local covered, other
		local function visible() return {IsHidden=function() return false end} end
		local function lookup(_, path)
			local root = "/InGame/MinimapPanel/"
			if path == root .. name .. "Panel" then
				if mode == "replaced" then error("control unavailable") end
				return panel
			end
			if path == root .. name .. "Button" and mode ~= "missing" then return button end
			if other and path == root .. "LensPanel" then return visible() end
			if covered and path == "/InGame/DiplomacyActionView" then return visible() end
		end
		local function clear() cleared=cleared+1 end
		local env = setmetatable({
			Controls=controls, ContextPtr={LookUpControl=lookup}, ExposedMembers=state,
			UIManager={GetPopupStack=function() return mode == "popup" and { "new" } or {} end},
			Game={GetLocalPlayer=function() return id end, GetLocalObserver=function() return observer end},
			Events={GameCoreEventPublishComplete=event(published)}, LuaEvents={CivvisSoloPlaying=event(playing)},
			OnLocalPlayerChanged=function(to, from)
				assert(from ~= nil and to ~= nil)
				changed=changed+1; clear()
			end,
			OnMapSearchPanelClosed=clear, OnMapSearchPanelOpened=clear,
		}, {__index=_G})
		run("MapSearchPanel_Civvis.lua", env)
		function panel:SetHide(hide)
			if self.hidden == hide then return end
			self.hidden = hide
			if hide then focus = false end
			if search then
				if hide then env.OnMapSearchPanelClosed() else env.OnMapSearchPanelOpened() end
			end
		end
		local function switch(to)
			local from = id
			id, observer = to, to
			env.OnLocalPlayerChanged(mode == "stale event" and from or id, from)
			panel:SetHide(true)
			button:SetSelected(false)
		end
		if mode ~= "inactive" then fire(playing); fire(playing) end
		local open = {person=0, seat=1, paired=mode ~= "unpaired"}
		state.CivvisSoloHandoff, state.CivvisSoloViewer = open, 0
		if mode == "no viewer" then state.CivvisSoloViewer=nil end
		switch(1)
		assert(panel.hidden and not button.selected and not focus)
		if mode == "split" then fire(published) end
		if mode == "reload" then state.CivvisSoloMark={} end
		covered, other = mode == "covered", mode == "other"
		if mode == "earlier return" then
			state.CivvisSoloHandoff, state.CivvisSoloViewer = nil, nil
			open.returned = state.CivvisSoloMark
		end
		if mode == "abandoned" then open.paired = nil end
		switch(0)
		state.CivvisSoloHandoff, state.CivvisSoloViewer = nil, nil
		if mode == "observer" then observer=1 end
		if mode ~= "unconfirmed" then open.returned=state.CivvisSoloMark end
		fire(published)
		local keep = mode == "paired" or mode == "filter" or mode == "unfocused" or mode == "earlier return"
		assert(panel.hidden ~= keep and button.selected == keep, name.." "..mode)
		assert(claims == (keep and target and 1 or 0))
		if keep and search then
			assert(cleared == 0 and changed == 0 and focus == target)
			panel:SetHide(true)
			assert(cleared == 1, "the person's own close still clears results")
			panel:SetHide(false)
			assert(cleared == 2, "the person's own next search is fresh")
		else
			assert(cleared > 0, name.." "..mode)
		end
		local last = changed
		switch(1); fire(published)
		assert(panel.hidden and changed == last+1)
	end
	for _,name in ipairs({"MapSearch","Lens","MapOptions","MapPinList"}) do minimap(name,"paired") end
	for _,mode in ipairs({"unfocused","filter","inactive","missing","blocked","unpaired","unconfirmed","reload",
			"observer","covered","other","no viewer","split","stale event","earlier return","abandoned",
			"replaced","unselected","popup"}) do minimap("MapSearch",mode) end
end

-- MapLabelManager builds labels while the temporary rival is local.
-- A satellite can reveal the full map here. Pass through every plot
-- update for the person, including a return in the same publication.
do
	local playing, plots = {}, {}
	local state = {CivvisSoloMark=function() end}
	local me, viewer, calls, context = 0, 0, 0, "UnitPanel"
	local function plot(x, y, visible, last)
		assert(x == 7 and y == 3 and visible == 2 and last == 9)
		calls = calls + 1
		return 8
	end
	local changed = event(plots)
	changed.Remove = function(cb)
		assert(#plots == 1 and cb == plots[1])
		table.remove(plots)
	end
	local env = setmetatable({
		ContextPtr={GetID=function() return context end},
		Game={GetLocalPlayer=function() return me end, GetLocalObserver=function() return viewer end},
		LuaEvents={CivvisSoloPlaying=event(playing)}, Events={PlotVisibilityChanged=changed},
		ExposedMembers=state,
	}, {__index=_G})
	local name = "ToolTipLoader_CivvisMap.lua"
	run(name, env)
	assert(#playing == 0)
	context = "MapLabelManager"
	run(name, env); run(name, env)
	-- ToolTipHelper is included before MapLabelManager defines this.
	env.OnPlotVisibilityChanged = plot
	changed.Add(plot)
	assert(#playing == 1 and plots[1] == plot)
	fire(playing); fire(playing)
	assert(#plots == 1)
	local function update(skip)
		local before = calls
		local result = plots[1](7, 3, 2, 9)
		if skip then assert(calls == before) else assert(calls == before + 1 and result == 8) end
	end
	update()
	local open = {person=0, seat=1, paired=true}
	state.CivvisSoloHandoff, state.CivvisSoloViewer = open, 0
	update()
	me, viewer = 1, 1
	update(true); update(true)
	me, viewer = 0, 0
	update()
	me = 1
	update()
	me, viewer = 2, 2
	update()
	me, viewer, state.CivvisSoloViewer = 1, 1, nil
	update()
	state.CivvisSoloViewer, open.paired = 0, false
	update()
	open.paired, state.CivvisSoloHandoff = true, nil
	update()
	state.CivvisSoloHandoff, state.CivvisSoloMark = open, function() end
	update()
end

-- UnitFlagManager hides every flag at both player changes. Only the
-- same fully bright flag, now visible again, may finish its second fade.
do
	local playing, publish = {}, {}
	local me, viewer, hidden = 0, 0, false
	local calls, finished, alpha = 0, 0, 1
	local state = {CivvisSoloMark=function() end}
	local env = setmetatable({
		ContextPtr={GetID=function() return "UnitFlagManager" end},
		Game={GetLocalPlayer=function() return me end, GetLocalObserver=function() return viewer end},
		LuaEvents={CivvisSoloPlaying=event(playing)}, Events={GameCoreEventPublishComplete=event(publish)},
		ExposedMembers=state, RevealedState={VISIBLE=2, REVEALED=1, HIDDEN=0},
	}, {__index=_G})
	local name = "ToolTipLoader_CivvisMap.lua"
	run(name, env); run(name, env)
	local function set(flag, value)
		calls = calls + 1
		flag.m_eVisibility = value
		flag.m_IsCurrentlyVisible = value == 2
		if value == 2 then alpha = flag.m_IsDimmed and .5 or 0 end
	end
	env.UnitFlag = {SetFogState=set}
	assert(env.UnitFlag.SetFogState == set and #playing == 1)
	fire(playing); fire(playing)
	assert(#publish == 1)
	local function root()
		return {GetAlpha=function() return alpha end, SetToEnd=function() finished, alpha = finished + 1, 1 end}
	end
	-- A unit hidden from the person can be revealed to the temporary
	-- rival. A visible then hidden sequence would leave its flag fading
	-- out over the person's map after the return.
	for _, mode in ipairs({"same","unpaired","missing","viewer","person","local","observer","stale"}) do
		local flag = {m_eVisibility=0, m_IsCurrentlyVisible=false}
		local mark = state.CivvisSoloMark
		local open = {seat=1, person=0, paired=mode~="unpaired"}
		state.CivvisSoloHandoff, state.CivvisSoloViewer = open, 0
		me, viewer = 1, 1
		if mode == "missing" then state.CivvisSoloHandoff = nil end
		if mode == "viewer" then state.CivvisSoloViewer = 1 end
		if mode == "person" then open.person = 1 end
		if mode == "local" then me = 2 end
		if mode == "observer" then viewer = 0 end
		if mode == "stale" then state.CivvisSoloMark = function() end end
		env.UnitFlag.SetFogState(flag, 2)
		assert(flag.m_IsCurrentlyVisible == (mode~="same"), "rival-only flag: " .. mode)
		me, viewer, state.CivvisSoloMark = 0, 0, mark
		env.UnitFlag.SetFogState(flag, 0)
		assert(not flag.m_IsCurrentlyVisible)
		env.UnitFlag.SetFogState(flag, 2)
		assert(flag.m_IsCurrentlyVisible and alpha == 0, "newly visible flags must fade in")
		fire(publish)
	end
	for _, mode in ipairs({"same","early","fresh","dim","spent","partial","hidden","force","combat","changed",
			"removed","observer","another","stale","ordinary","late","incompatible","replaced"}) do
		local done, count = finished, calls
		local current = {FlagRoot=root(), Anchor={IsHidden=function() return hidden end}}
		local flag = {m_Instance=current, m_IsCurrentlyVisible=true, m_eVisibility=2}
		local open = {seat=1, person=0, paired=mode~="ordinary"}
		state.CivvisSoloHandoff, state.CivvisSoloViewer = open, 0
		me, viewer, hidden, alpha = 1, 1, false, 1
		if mode == "dim" then flag.m_IsDimmed, alpha = true, .5 end
		if mode == "partial" then alpha = .4 end
		if mode == "fresh" then flag.m_IsCurrentlyVisible, flag.m_eVisibility = false, 0 end
		if mode == "force" then flag.m_IsForceHide = true end
		if mode == "incompatible" then current.FlagRoot.GetAlpha = nil end
		env.UnitFlag.SetFogState(flag, 0)
		assert(not flag.m_IsCurrentlyVisible and done == finished)
		if mode == "late" then fire(publish) end
		me, viewer = 0, 0
		if mode ~= "early" then
			state.CivvisSoloHandoff, state.CivvisSoloViewer = nil, nil
			open.returned = state.CivvisSoloMark
		end
		if mode == "changed" then current.FlagRoot = root() end
		if mode == "removed" then flag.m_Instance = nil end
		if mode == "combat" then flag.m_IsForceHide = true end
		if mode == "hidden" then hidden = true end
		if mode == "spent" then flag.m_IsDimmed = true end
		if mode == "observer" then viewer = 3 end
		if mode == "another" then me, viewer = 3, 3 end
		if mode == "stale" then open.returned = function() end end
		if mode == "replaced" then state.CivvisSoloMark = function() end end
		env.UnitFlag.SetFogState(flag, 2)
		assert(calls == count + 2 and flag.m_IsCurrentlyVisible)
		if mode == "same" or mode == "early" then
			assert(finished == done + 1 and alpha == 1, mode)
		else
			assert(finished == done, mode)
		end
		if mode == "spent" or mode == "dim" then assert(alpha == .5) end
		fire(publish)
		local prior = finished
		env.UnitFlag.SetFogState(flag, 0)
		env.UnitFlag.SetFogState(flag, 2)
		assert(finished == prior, "later changes must animate")
	end
end

-- A banner can be entered during load. Its listeners may be attached
-- after CivvisSoloPlaying, and the trade route chooser can open before
-- the cursor leaves. Respond to the preview's actual paint and clear.
do
	local function check(mode)
		local playing, enter, leave, changed = {}, {}, {}, {}
		local state, player, observer = {CivvisSoloMark={}}, 0, 0
		local selected, interface = nil, 1
		local on, cleared, off = mode == "already on", false, 0
		local layer = 13
		local lens = {
			CreateLensLayerHash=function(name) assert(name == "City_Yields"); return layer end,
			IsLayerOn=function(key) assert(key == layer); return on end,
			SetLayerHexesArea=function(key, id, plots) assert(plots[1] == 2); return id, key end,
			ToggleLayerOn=function(key) if key == layer then on=true end; return key end,
			ClearLayerHexes=function(key)
				if key == layer then cleared=true end
				return false, key
			end,
			ToggleLayerOff=function(key)
				assert(cleared and on and key == layer, "the add-on finishes with its own tiles first")
				off, on = off+1, false
			end,
		}
		local env = setmetatable({
			ContextPtr={GetID=function() return "PlotInfo_Citizens" end},
			Game={GetLocalPlayer=function() return player end, GetLocalObserver=function() return observer end},
			UI={GetInterfaceMode=function() return interface end, GetHeadSelectedCity=function() return selected end},
			InterfaceModeTypes={SELECTION=1, CITY_MANAGEMENT=2, MAKE_TRADE_ROUTE=3},
			UILens=lens, Events={InterfaceModeChanged=event(changed)},
			LuaEvents={CityBannerButton_OnEnter=event(enter), CityBannerButton_OnExit=event(leave),
				CivvisSoloPlaying=event(playing)},
			ExposedMembers=state,
		}, {__index=_G})
		run("ToolTipLoader_CivvisMap.lua", env)
		run("ToolTipLoader_CivvisMap.lua", env)
		local function draw(id)
			if mode ~= "no plots" then
				local a,b = env.UILens.SetLayerHexesArea(layer, id, {2})
				assert(a == id and b == layer)
			end
			if mode == "no activation" then on=true
			else assert(env.UILens.ToggleLayerOn(layer) == layer) end
		end
		local function clear(key)
			local a,b = env.UILens.ClearLayerHexes(key)
			assert(a == false and b == key)
		end
		if mode ~= "different UI" then env.ShowCitizens=draw; env.HideCitizens=clear end
		if mode ~= "inactive" then fire(playing); fire(playing) end
		enter[#enter+1], leave[#leave+1] = draw, clear
		if mode == "selection" then selected = {} end
		if mode == "handoff" then state.CivvisSoloHandoff = {} end
		if mode == "rival" then state.CivvisSoloViewer=0; player=1; observer=1 end
		fire(enter, mode == "foreign" and 2 or player)
		assert(env.UILens.IsLayerOn(layer) and off == 0)
		fire(leave, layer+1)
		assert(not cleared and on and off == 0)
		if mode == "reload" then state.CivvisSoloMark={} end
		if mode == "city" then selected={} end
		if mode == "trade" then interface=3; fire(changed, 1, 3) end
		if mode == "management" then interface=2 end
		if mode == "other view" then interface=4 end
		if mode == "observer" then observer=1 end
		if mode == "already off" then on=false end
		if mode == "another context" then lens.ClearLayerHexes(layer); assert(off == 0) end
		fire(leave, layer)
		local owned = mode == "matched" or mode == "trade" or mode == "another context"
		assert(off == (owned and 1 or 0), mode)
		assert(on == (not owned and mode ~= "already off"), mode)
		on=true
		fire(leave, layer)
		assert(off == (owned and 1 or 0), "ignore a second clear")
	end
	for _,mode in ipairs({"matched","trade","already on","already off","inactive","no plots","no activation",
			"different UI","selection","handoff","rival","foreign","reload","city","management","other view",
			"observer","another context"}) do check(mode) end
end

-- The tooltip extension loads several times before the production
-- panel finishes registering its player-change listener.
do
	local playing, changed, calls = {}, {}, {}
	local hidden, city = true, nil
	local state = {CivvisSoloMark=function() end}
	local env = setmetatable({
		ContextPtr={GetID=function() return "ProductionPanel" end, IsHidden=function() return hidden end},
		UI={GetHeadSelectedCity=function() return city end},
		LuaEvents={CivvisSoloPlaying=event(playing)},
		Events={LocalPlayerChanged=event(changed)},
		ExposedMembers=state,
	}, {__index=_G})
	local name = "ToolTipLoader_CivvisProduction.lua"
	run(name, {ContextPtr={GetID=function() return "Other" end}})
	run(name, env); run(name, env)
	local function refresh(id) calls[#calls + 1] = id end
	env.OnLocalPlayerChanged = refresh
	env.Events.LocalPlayerChanged.Add(refresh)
	env.Events.LocalPlayerChanged.Remove = function(f)
		assert(f == changed[1]); table.remove(changed, 1)
	end
	local pair = {paired=true, seat=3, person=1}
	state.CivvisSoloHandoff, state.CivvisSoloViewer = pair, 1
	fire(changed, 3) -- untouched without an active CIVVIS controller
	fire(playing); fire(playing)
	assert(#changed == 1)
	fire(changed, 1) -- no outbound event
	fire(changed, 3); fire(changed, 1)
	fire(changed, 3)
	pair.returned = state.CivvisSoloMark
	state.CivvisSoloHandoff, state.CivvisSoloViewer = nil, nil
	state.CivvisSoloOpen = {seat=4, person=1}
	fire(changed, 1) -- control has already passed to the next rival
	assert(table.concat(calls, ",") == "3,1", "a hidden panel closed during End Turn")
	state.CivvisSoloHandoff, state.CivvisSoloViewer = pair, 1
	fire(changed, 3)
	state.CivvisSoloMark, state.CivvisSoloHandoff = function() end, nil
	fire(changed, 1) -- a reload between callbacks
	state.CivvisSoloHandoff = pair
	hidden = false
	fire(changed, 3); fire(changed, 1)
	hidden, city = true, {}
	fire(changed, 3); fire(changed, 1)
	city, state.CivvisSoloViewer = nil, nil
	fire(changed, 3)
	state.CivvisSoloViewer, pair.paired = 1, nil
	fire(changed, 3); fire(changed, 1)
	assert(table.concat(calls, ",") == "3,1,1,3,1,3,1,3,3,1")
end

for _, screen in ipairs({"TechTree", "CivicsTree"}) do
	local playing, changed, builds = {}, {}, {}
	local capability = screen == "TechTree" and "CAPABILITY_TECH_TREE" or "CAPABILITY_CIVICS_TREE"
	local enabled = false
	local env = setmetatable({
		ContextPtr = { GetID = function() return screen end },
		HasCapability = function(name) return enabled and name == capability end,
		LuaEvents = { CivvisSoloPlaying = event(playing) },
		Events = { LocalPlayerChanged = event(changed) },
		ExposedMembers = {},
	}, {__index=_G})
	run("TechFilterFunctions_Civvis.lua", env)
	local callback = screen == "TechTree" and "BuildTree" or "OnLocalPlayerChanged"
	local function refresh(id) builds[#builds + 1] = id end
	env[callback] = refresh
	env.Events.LocalPlayerChanged.Add(refresh)
	env.Events.LocalPlayerChanged.Remove = function(f)
		assert(f == changed[1]); table.remove(changed, 1)
	end
	fire(changed, 4)
	fire(playing)
	assert(changed[1] == refresh, "leave a disabled tree alone")
	enabled = true
	fire(playing); fire(playing)
	env.ExposedMembers.CivvisSoloOpen = {paired=true, seat=3, person=1}
	env.ExposedMembers.CivvisSoloViewer = 1
	fire(changed, 1) -- a genuine return without the temporary change
	fire(changed, 3); fire(changed, 1); fire(changed, 5)
	fire(changed, 3)
	env.ExposedMembers.CivvisSoloOpen = {paired=true, seat=3, person=1}
	fire(changed, 1) -- the saved game replaced this pair
	env.ExposedMembers.CivvisSoloOpen.paired = nil
	fire(changed, 3)
	env.ExposedMembers.CivvisSoloOpen = nil
	fire(changed, 1)
	assert(table.concat(builds, ",") == "4,1,5,1,3,1")
	local state = env.ExposedMembers
	state.CivvisSoloMark = function() end
	for _, reload in ipairs({false, true}) do
		local pair = {paired=true, seat=3, person=1}
		state.CivvisSoloHandoff = pair
		fire(changed, 3)
		pair.returned = state.CivvisSoloMark
		state.CivvisSoloHandoff = nil
		if reload then state.CivvisSoloMark = function() end end
		fire(changed, 1)
		assert(#builds == (reload and 7 or 6))
	end
	if screen == "CivicsTree" then
		env.Events.LocalPlayerChanged.Remove(env.OnLocalPlayerChanged)
		assert(#changed == 0)
	else
		assert(env.BuildTree == refresh, "only wrap the player-change event")
	end
end
do
	local id, rebuilds, seen = 2, 0, {}
	local open = {paired=true, seat=4, person=2}
	local state = {CivvisSoloOpen=open, CivvisSoloViewer=2}
	local function fog(owner, city, value) seen[#seen + 1] = owner .. city .. value end
	local env = setmetatable({
		ExposedMembers=state, Game={GetLocalPlayer=function() return id end},
		OnLocalPlayerChanged=function(now) assert(id==now); rebuilds=rebuilds+1 end,
		OnCityVisibilityChanged=fog, OnDistrictVisibilityChanged=fog, OnImprovementVisibilityChanged=fog,
	}, {__index=_G})
	run("CityBannerManager_Civvis.lua", env)
	local function change(now) id=now; env.OnLocalPlayerChanged(now) end
	change(4)
	env.OnCityVisibilityChanged(4, 1, 2)
	env.OnDistrictVisibilityChanged(4, 2, 2)
	env.OnImprovementVisibilityChanged(4, 3, 2)
	change(2)
	env.OnCityVisibilityChanged(4, 1, 0)
	env.OnDistrictVisibilityChanged(2, 2, 1)
	env.OnImprovementVisibilityChanged(2, 3, 2)
	assert(rebuilds==0 and table.concat(seen,",")=="410,221,232")
	change(4)
	state.CivvisSoloMark = function() end
	open.returned = state.CivvisSoloMark
	state.CivvisSoloOpen = {seat=5, person=2}
	change(2)
	assert(rebuilds==0, "keep the banners when gameplay already advanced")
	state.CivvisSoloMark = function() end
	state.CivvisSoloOpen = open
	-- An unrelated player change, a replaced turn and a longer
	-- handoff all use the original rebuild and visibility handlers.
	change(4); change(5)
	change(4); state.CivvisSoloOpen=nil; change(2)
	open.paired=nil; state.CivvisSoloOpen=open
	change(4); env.OnCityVisibilityChanged(4, 1, 2); change(2)
	assert(rebuilds==4 and seen[4]=="412")
end
-- Loading a save constructs a persistent planner once per seat, even
-- late in a game. The extra room ends on that seat's very next turn.
do
	local h = game(0, {embedded = true, lineup = "site"})
	fire(h.hooks.loaded)
	local function release(seat, mb)
		h.X.CivvisSoloOpen = {seat=seat, person=0, turn=51}
		h.memory = mb
		h.X.CivvisSoloRelease()
		return h.cleared or 0
	end
	assert(release(1, 360) == 1)
	assert(release(2, 205) == 1 and release(3, 281) == 1, "batch new engines")
	assert(release(4, 322) == 2, "never defer 192 MB of new allocations")
	assert(release(2, 194) == 3, "apply the normal limit after startup")
end
-- The first turn allows more growth. Only a completed sweep moves the
-- baseline, including across the sign change and the 4 GiB wrap.
local function cleanup(stays, mode, first)
	local h = game(0, {embedded=true, lineup="site"})
	fire(h.hooks.loaded)
	h.stays = stays
	if first then
		-- Set the baseline from a different seat so seat 1 is new.
		h.X.CivvisSoloOpen = {seat=2, person=0, turn=6}
		h.X.CivvisSoloRelease()
	else
		h.toFirst(); h.close(1)
	end
	h.toFirst()
	assert(h.cleared == 1 and h.X.CivvisSoloOpen.seat == 1)
	local function frame(mb)
		h.memory = stays + mb
		h.frame(.01)
	end
	local limit = first and 192 or 16
	frame(-1); frame(limit - 1 / 1024)
	h.processing = true; frame(limit); h.processing = nil
	h.busy = .005; frame(limit)
	assert(not h.steps)
	h.noStep = mode == "unavailable"
	if mode == "done" then h.swept = stays + 9 end
	frame(limit)
	assert(h.steps == 1 and h.stepSize == (first and 64 or 16) * 1024, "one bite a draw, larger the more there is")
	frame(limit + 7)
	assert(h.steps == (mode == "partial" and 2 or 1))
	h.X.CivvisSoloClose(1, "agent")
	local before = h.steps
	frame(first and 192 or 64)
	assert(h.steps == before)
	h.X.CivvisSoloRelease()
	assert(h.cleared == (mode == "unavailable" and 2 or 1), "bites leave nothing to clear in one go")
	-- Where the bites never come to an end, a whole clearing is still the last resort.
	local function release(mb)
		h.X.CivvisSoloOpen = {seat=1, person=0, turn=8}
		h.memory = stays + mb; h.X.CivvisSoloRelease()
		return h.cleared
	end
	if mode == "partial" then
		assert(release(511) == 1); assert(release(512) == 2 and h.memory == stays)
		assert(release(70) == 2)
	elseif mode == "unavailable" then
		assert(release(63) == 2); assert(release(64) == 3)
	end
end
for _, stays in ipairs({130, 2040, 4090}) do
	for _, mode in ipairs({"done", "partial", "unavailable"}) do
		cleanup(stays, mode, true)
		cleanup(stays, mode, false)
	end
end
do
	local h = game(0, {app=true, age=1, lineup="mixed"})
	fire(h.hooks.loaded); h.toFirst()
	assert(not h.X.CivvisSoloOpen.sweep)
	h.close(1); h.toFirst()
	assert(not h.X.CivvisSoloOpen.sweep)
end
-- The user can drag a fraction of a tile or zoom without crossing
-- a tile boundary. Do not mistake a stationary cursor for a drag.
do
	local h = game(0, {embedded=true, lineup="site"})
	local x, y, zoom, moving = 117, 34, .5
	h.shared.UI.GetMapLookAtWorldTarget = function() return x, y end
	h.shared.UI.GetPlotCoordFromWorld = function() return 11, 3 end
	h.shared.UI.GetMapZoom = function() return zoom end
	local advance = h.scheduler.advance
	h.scheduler.advance = function(open, dt, changing)
		moving = changing == true
		return advance(open, dt, changing)
	end
	fire(h.hooks.loaded); h.toFirst()
	local function draw(expect)
		moving = nil
		h.frame(.01); assert(moving == expect, "camera motion at "..x..", "..y..", "..zoom)
	end
	draw(false); draw(false)
	x = 117.5; draw(true)
	y = 34.5; draw(true)
	draw(false)
	zoom = .51; draw(true)
	draw(false)
	x = x + 0.00001; draw(false)
	-- The target reaches its final hex before the camera gets there.
	-- Sample one point on the map, offset from that target by the tilt.
	local wx, wy = 364, 274
	h.shared.UI.GetWorldFromNormalizedScreenPos_NoWrap = function() return wx, wy end
	draw(false)
	wx = wx + 12; draw(true)
	wy = wy - 3; draw(true)
	wx = wx + .002; draw(false)
	h.localPlayer = 1; y, wy = 64, 500; draw(false)
	h.localPlayer = 0; draw(false)
end

-- Rival movement, combat during the private handoff, and the next
-- camera update use the person's sight, even when the rival is local.
do
	local h = game(0, {embedded=true, lineup="site"})
	local style, quick, stealth = 1, false, false
	h.shared.Options = {GetUserOption=function() return style end}
	h.shared.UserConfiguration = {IsQuickMovement=function() return quick end, IsQuickCombat=function() return quick end}
	h.shared.PlayersVisibility = {[0]={
		IsVisible=function(_,x,y) return x==6 and y<10 end,
		IsUnitVisible=function() return not stealth end
	}, [1]={IsVisible=function() return true end}}
	h.shared.UnitManager.GetUnit=function() return {GetX=function() return 6 end, GetY=function() return 3 end} end
	fire(h.hooks.loaded); h.toFirst(); h.frame(.01)
	local function move() fire(h.hooks.move,1,42,6,3,true) end
	local function fight(y) fire(h.hooks.attack,{{playerID=1},{playerID=0},x=6,y=y}) end
	-- The Mac event carries only player, unit and plot coordinates.
	local function macMove() fire(h.hooks.move,1,42,6,3) end
	stealth=true; move(); macMove(); stealth=false
	fire(h.hooks.move,1,42,6,18)
	fire(h.hooks.move,1,42,6,3,false); fire(h.hooks.move,2,42,6,3,true)
	style=0; move(); fight(4); style=1; quick=true; move(); fight(4); quick=false
	assert(not h.camera,"disabled, hidden or unrelated")
	macMove(); assert(h.camera and h.camera[1]==6 and h.camera[2]==3, "visible four-argument move")
	h.camera=nil
	move(); assert(h.camera and h.camera[1]==6 and h.camera[2]==3, "visible movement")
	h.agent.UI.RequestAction("end")
	for _=1,12 do h.frame(.1) end
	assert(h.localPlayer==1 and h.observer==0)
	fight(5); move(); fire(h.hooks.camera)
	assert(h.camera[1]==6 and h.camera[2]==5, "keep the visible attack in view")
	fire(h.hooks.done); fight(18); fire(h.hooks.camera)
	assert(h.camera[2]==5, "ignore a battle outside the person's sight")
	h.shutdown(); h.camera=nil; move(); assert(not h.camera)
end
-- Combat is a temporary camera target. A missing end notification on
-- one seat must not silence the next seat's visible movement.
-- The game uses role keys. On Mac the defender was in slot 1 and
-- slot 2 held an unused participant. Also exercise a different layout.
for _,roles in ipairs({{ATTACKER=0,DEFENDER=1,INTERCEPTOR=2},{ATTACKER=1,DEFENDER=2,INTERCEPTOR=3}}) do
	local h = game(0, {embedded=true, lineup="site",roles=roles})
	local hidden, style, restore
	local zoom = .45
	h.shared.Options = {GetUserOption=function(_, key)
		if key == "LookAtPlayerOffTurnCombatZoomLevel" then return .77 end
		return style
	end}
	h.shared.UserConfiguration = {IsQuickMovement=function() return false end, IsQuickCombat=function() return false end}
	h.shared.ComponentType = {UNIT=7}
	h.shared.PlayersVisibility = {[0]={IsVisible=function() return true end,
		IsUnitVisible=function(_,unit) return unit.id ~= hidden end}}
	h.shared.UnitManager.GetUnit=function(_,id)
		return {id=id, GetX=function() return 8 end, GetY=function() return 3 end}
	end
	h.shared.UI.GetMapZoom=function() return zoom end
	h.shared.UI.SetRestoreMapZoom=function(value) restore = value end
	h.shared.UI.RestoreMapZoom=function() zoom, restore = restore, nil end
	fire(h.hooks.loaded); h.toFirst(); h.frame(.01)
	local function fight(defender, attacker, interceptor)
		h.camera = nil
		fire(h.hooks.attack,{[roles.ATTACKER]={playerID=attacker or 1,componentType=7,componentID=42},
			[roles.DEFENDER]={playerID=defender,componentType=7,componentID=43},
			[roles.INTERCEPTOR]={playerID=interceptor or -1,componentID=-1},x=6,y=4})
		return h.camera
	end
	style = 2
	assert(fight(63), "a visible shot at a barbarian must follow the active attacker")
	zoom = h.camera[3] or zoom
	-- No CombatVisEnd for this first seat. Reserve the next rival
	-- directly, as the first seat left without its normal End Turn.
	h.close(1); h.X.CivvisSoloMark(2, true); h.open(2); h.frame(.01)
	assert(h.X.CivvisSoloOpen and h.X.CivvisSoloOpen.seat == 2)
	h.camera=nil; fire(h.hooks.move,2,44,8,3)
	assert(h.camera and h.camera[1]==8, "an old fight blocked movement on the next seat")
	assert(zoom == .45 and not restore, "an unfinished fight left the camera zoomed")
	fire(h.hooks.done); h.close(2); h.toFirst(); h.frame(.01)
	style = 1
	assert(not fight(1,2), "the current seat is the defender, not the attacker")
	fire(h.hooks.done)
	hidden = 42
	assert(not fight(2,1,0), "a hidden attacker must not direct the camera")
	fire(h.hooks.done)
	hidden = 43
	assert(not fight(2), "a hidden defender must not direct the camera")
	fire(h.hooks.done)
	assert(fight(0), "a player still sees an attack against their own unit")
	fire(h.hooks.done)
	hidden, style = nil, 2
	assert(fight(2) and h.camera[3] == .77 and restore == .45, "use off-turn combat zoom and preserve the original")
	zoom = .77; h.frame(.05)
	fire(h.hooks.done); h.shared.UI.RestoreMapZoom()
	for _=1,4 do h.frame(.1) end
	h.camera = nil; fire(h.hooks.move,1,44,8,3)
	assert(h.camera and h.camera[1] == 8, "combat zoom and restoration are not manual input")
	h.agent.UI.RequestAction("end")
	for _=1,12 do h.frame(.1) end
	assert(h.localPlayer==1 and h.observer==0)
	assert(fight(2)); fire(h.hooks.camera)
	assert(h.camera[3] == .77, "the handoff must keep combat zoom until playback ends")
	fire(h.hooks.done); fire(h.hooks.camera)
	assert(h.camera[3] == .45, "return to the person's zoom after combat")
end
-- Move and Zoom: every fight must hand back the person's own zoom level. The
-- map glides between levels, so a fight can begin while the one before it is
-- still on screen, or while the map is still on its way back.
do
	local HOME, NEAR = .45, .77
	local function scene(why, play)
		local h = game(0, {embedded=true, lineup="site"})
		local m = {zoom=HOME, aim=HOME, unit={8,3}, at={11,3}, h=h}
		h.shared.Options = {GetUserOption=function(_, key)
			return key == "LookAtPlayerOffTurnCombatZoomLevel" and NEAR or 2
		end}
		h.shared.UserConfiguration = {IsQuickMovement=function() return false end, IsQuickCombat=function() return false end}
		h.shared.PlayersVisibility = {[0]={IsVisible=function() return true end, IsUnitVisible=function() return true end}}
		h.shared.UnitManager.GetUnit=function() return {GetX=function() return m.unit[1] end, GetY=function() return m.unit[2] end} end
		h.shared.Map = h.shared.Map or {}
		h.shared.Map.GetPlotDistance=function(a,b,c,d) return math.max(math.abs(a-c), math.abs(b-d)) end
		local ui = h.shared.UI
		ui.GetPlotCoordFromWorld=function() return m.at[1], m.at[2] end
		ui.GetMapZoom=function() return m.zoom end
		ui.SetRestoreMapZoom=function(value) m.restore = value end
		ui.RestoreMapZoom=function() if m.restore then m.aim, m.restore = m.restore, nil end end
		ui.LookAtPlot=function(x,y,level,_,now)
			h.camera = {x,y,level}
			if level then m.aim = level; if now then m.zoom = level end end
		end
		fire(h.hooks.loaded); h.toFirst(); h.frame(.01)
		function m.draw(count)
			for _=1,count do
				local step = m.aim - m.zoom
				m.zoom = math.abs(step) <= .04 and m.aim or m.zoom + (step > 0 and .04 or -.04)
				h.frame(.05)
			end
		end
		-- CameraManager.lua:19-49 runs first and handles the person's own fights.
		function m.fight(defender)
			h.camera = nil
			if defender == 0 then m.aim, m.restore = NEAR, m.zoom end
			fire(h.hooks.attack,{{playerID=1},{playerID=defender or 2},x=6,y=4})
			return h.camera ~= nil
		end
		function m.done() ui.RestoreMapZoom(); fire(h.hooks.done) end
		function m.move(x)
			h.camera, m.unit = nil, {x,3}; fire(h.hooks.move,1,44,x,3)
			return h.camera ~= nil and h.camera[1] == x
		end
		play(m, m.fight, m.draw, m.done)
		m.draw(20)
		local own = m.own or HOME
		assert(m.zoom == own, why..": the map stayed at "..m.zoom..", not "..own)
	end
	scene("one fight", function(m, fight, draw, done)
		assert(fight()); draw(12); assert(m.zoom == NEAR); done()
	end)
	scene("a second fight before the first one ended", function(_, fight, draw, done)
		assert(fight()); draw(12); assert(fight()); draw(3); done()
	end)
	scene("a second fight on the way in", function(_, fight, draw, done)
		assert(fight()); draw(3); assert(fight()); draw(12); done()
	end)
	scene("a second fight on the way back", function(m, fight, draw, done)
		assert(fight()); draw(12); done(); draw(3); assert(m.zoom ~= HOME and m.zoom ~= NEAR)
		assert(fight()); draw(12); done()
	end)
	scene("a volley of short fights", function(_, fight, draw, done)
		for _=1,6 do assert(fight()); draw(4); done(); draw(2) end
	end)
	scene("an attack on the person right after", function(_, fight, draw, done)
		assert(fight()); draw(12); assert(fight(0)); draw(3); done()
	end)
	scene("an attack on the person on the way back", function(_, fight, draw, done)
		assert(fight()); draw(12); done(); draw(3); assert(fight(0)); draw(12); done()
	end)
	-- A unit that moves while the map returns must not read as the person zooming.
	scene("moves on the way back", function(m, fight, draw, done)
		assert(fight()); draw(12); done(); draw(2)
		assert(m.move(9)); draw(4)
		assert(m.move(10), "the way back from a fight stopped the camera following")
	end)
	scene("a move, then a fight, on the way back", function(m, fight, draw, done)
		assert(fight()); draw(12); done(); draw(2)
		assert(m.move(9)); draw(1); assert(fight()); draw(12); done()
	end)
	scene("a fight long after one that never ended", function(m, fight, draw, done)
		assert(fight()); draw(12)
		m.at = {40,40}; draw(1); assert(not fight(), "the person is looking around")
		draw(165); assert(fight()); draw(3); done()
	end)
	-- The person's own zoom, set once the map is still, is the new level.
	scene("the person's new zoom", function(m, fight, draw, done)
		assert(fight()); draw(12); done(); draw(20)
		m.zoom, m.aim, m.own = .6, .6, .6; draw(1)
		assert(not fight(), "leave the map alone just after the person zoomed")
		draw(165); assert(fight()); draw(12); done()
	end)
	-- The hand-back puts the map where it was. Halfway home is not a place.
	scene("a rival that finished with the map halfway home", function(m, fight, draw, done)
		assert(fight()); draw(12); done(); draw(2); assert(m.zoom ~= HOME and m.zoom ~= NEAR)
		m.h.agent.UI.RequestAction("end")
		m.aim = m.zoom
		for _=1,30 do m.h.frame(.05) end
	end)
	scene("a missed end before the next rival", function(m, fight, draw)
		assert(fight()); draw(12); assert(fight(0)); draw(3)
		m.h.close(1); m.h.X.CivvisSoloMark(2, true); m.h.open(2)
	end)
end
-- The camera leaves a person who looks around alone. The map glides one tile
-- a frame to where LookAtPlot sent it, unless `now` asks for a jump.
do
	local h = game(0, {embedded=true, lineup="site"})
	local at, goal, city = {11,3}, nil, nil
	h.shared.Options = {GetUserOption=function() return 1 end}
	h.shared.UserConfiguration = {IsQuickMovement=function() return false end, IsQuickCombat=function() return false end}
	h.shared.PlayersVisibility = {[0]={IsVisible=function() return true end, IsUnitVisible=function() return true end}}
	local there = {}
	h.shared.UnitManager.GetUnit=function() return {GetX=function() return there[1] end, GetY=function() return there[2] end} end
	h.shared.Map = h.shared.Map or {}
	h.shared.Map.GetPlotDistance = function(a,b,c,d) return math.max(math.abs(a-c), math.abs(b-d)) end
	h.shared.UI.GetPlotCoordFromWorld = function() return at[1], at[2] end
	h.shared.UI.GetHeadSelectedCity = function() return city and {GetID=function() return city end} end
	h.shared.UI.LookAtPlot = function(x,y,_,_,now)
		h.camera, goal = {x,y}, {x,y}
		if now then at = {x,y} end
	end
	local function frames(seconds)
		for _=1,seconds*10 do
			if goal then for i=1,2 do at[i] = at[i] + math.max(-1, math.min(1, goal[i]-at[i])) end end
			h.frame(.1)
		end
	end
	local function moved(x,y) there, h.camera = {x,y}, nil; fire(h.hooks.move,1,42,x,y); return h.camera ~= nil end
	local function drag(x,y) goal = nil; at = {x,y}; h.frame(.1) end
	fire(h.hooks.loaded); h.toFirst(); frames(.2)
	assert(h.localPlayer==0, "the rival is still thinking")
	-- Its own way there is no move of the person's, nor is a new place on the way.
	assert(moved(20,3)); frames(.4); assert(at[1]==15 and moved(12,9)); frames(1)
	assert(at[1]==12 and at[2]==9 and moved(14,9)); frames(.5)
	-- The person goes elsewhere: nothing pulls the map back, until it has rested.
	drag(30,20); assert(not moved(14,9), "the person has just moved the map")
	frames(5); drag(31,20); frames(5); assert(not moved(14,9), "each move starts the pause again")
	frames(3.5); assert(moved(14,9), "following goes on after the pause")
	-- So does a move against the way the map glides.
	frames(.3); drag(40,20); assert(not moved(14,9), "the person stopped the map on its way")
	-- Civ VI itself shows them a fight of their own. One between others waits.
	local function fight(owner) h.camera = nil; fire(h.hooks.attack,{{playerID=1},{playerID=owner},x=5,y=5}); fire(h.hooks.done); return h.camera ~= nil end
	assert(not fight(2) and fight(0)); frames(4.5)
	assert(at[1]==5 and not moved(14,9), "the pause has not begun anew"); frames(4); assert(moved(14,9)); frames(1)
	-- A city opened meanwhile holds the camera for as long as it stays open. (A turn
	-- of 45 seconds ends by itself: this one is at 35.)
	city = 7; frames(9); assert(not moved(20,3), "the person looks at a city")
	city = nil; frames(.1); assert(moved(20,3)); frames(1)
	-- During the handoff the map stays where the person put it.
	drag(33,20); h.agent.UI.RequestAction("end")
	for _=1,12 do h.frame(.1) end
	assert(h.localPlayer==1 and not moved(14,9)); fire(h.hooks.camera)
	assert(at[1]==33 and at[2]==20, "the handoff keeps the person's place")
end
-- A zoom or a short drag can leave the same hex under the center.
-- The unit move may be delivered before the next update.
for _, style in ipairs({"drag", "zoom", "settled", "glide", "jitter"}) do
	local h = game(0, {embedded=true, lineup="site"})
	local x, y, zoom = 1280, 388, .707
	h.shared.Options = {GetUserOption=function() return 1 end}
	h.shared.UserConfiguration = {IsQuickMovement=function() return false end, IsQuickCombat=function() return false end}
	h.shared.PlayersVisibility = {[0]={IsVisible=function() return true end, IsUnitVisible=function() return true end}}
	h.shared.UnitManager.GetUnit = function() return {GetX=function() return 82 end, GetY=function() return 40 end} end
	h.shared.Map = {GetPlotDistance=function(a,b,c,d) return math.max(math.abs(a-c), math.abs(b-d)) end}
	h.shared.UI.GetMapLookAtWorldTarget = function() return x, y end
	h.shared.UI.GetMapZoom = function() return zoom end
	h.shared.UI.GetPlotCoordFromWorld = function(xx) return math.floor((xx-1280)/64+.5)+73, 40 end
	local function follows()
		h.camera = nil
		fire(h.hooks.move, 1, 42, 82, 40)
		return h.camera ~= nil
	end
	fire(h.hooks.loaded); h.toFirst(); h.frame(.01)
	if style == "settled" or style == "glide" then
		assert(follows())
		-- One long frame before the first motion should not end the glide.
		h.frame(.4)
		x = x + 9; h.frame(.02)
		assert(follows(), "still on the way")
		x = 1280 + 9*64; h.frame(.02)
		for _=1,4 do h.frame(.09) end
	end
	if style == "zoom" then zoom = .57
	elseif style == "jitter" or style == "glide" then x = x + .003; zoom = zoom + .00001
	else x, y = x + 7.125, y - 4.25 end
	if style == "settled" then h.frame(.02) end
	if style == "jitter" or style == "glide" then
		assert(follows(), style)
	else
		assert(not follows(), "leave the map alone after "..style)
		h.frame(.03)
		assert(not follows(), "still paused after "..style)
		for _=1,82 do h.frame(.1) end
		assert(follows(), "resume after "..style)
	end
end
-- A click can arrive before the first update of a rival's turn.
-- A selection carried over from our own turn still permits following.
local function inspection(kind, mode)
	local h = game(0, {embedded=true, lineup="site"})
	local item = (mode == "carried" or mode == "changed" or mode == "closed") and 7 or nil
	h.shared.Options = {GetUserOption=function() return 1 end}
	h.shared.UserConfiguration = {IsQuickMovement=function() return false end}
	h.shared.PlayersVisibility = {[0]={IsVisible=function() return true end, IsUnitVisible=function() return true end}}
	h.shared.UnitManager.GetUnit = function() return {GetX=function() return 8 end, GetY=function() return 5 end} end
	h.shared.UI["GetHeadSelected"..kind] = function() return item and {GetID=function() return item end} end
	fire(h.hooks.loaded); h.toFirst()
	if mode == "late" then h.frame(.04) end
	if mode == "closed" then item = nil
	elseif mode ~= "carried" then item = 8 end
	h.frame(.04)
	local function follows()
		h.camera = nil
		fire(h.hooks.move, 1, 42, 8, 5)
		return h.camera ~= nil
	end
	assert(follows() == (mode == "carried" or mode == "closed"), "inspecting " .. kind .. " at first update: " .. mode)
	item = nil; h.frame(.04)
	assert(follows(), "following after closing " .. kind)
end
for _, mode in ipairs({"carried", "first", "changed", "closed", "late"}) do
	inspection("City", mode)
	inspection("Unit", mode)
end
-- The remaining fixtures use desktop, missing-app and scripted seats
-- that the Workshop loader does not create. Let the source harness set
-- those up, but keep running the packaged adapter and agent for their
-- orders, including requests to the person and withdrawn trades.
stagedHandoff = false

-- The seat is marked while the person's turn opens and as it ends, and only a seat of
-- ours. In between it is the computer player they can trade with and save.
local g = game()
g.open(0)
assert(g.slot[1] == 1, "seat 1 is a computer player for all of the person's open turn")
g.close(0)
assert(g.slot[1] == 3 and g.told == 1, "seat 1 is marked as the person's turn ends")
g.open(1)
assert(type(g.X.CivvisSoloOpen) == "table" and g.X.CivvisSoloOpen.seat == 1, "its turn is ours")
assert(g.slot[2] == 1, "Firaxis' seat 2 is left alone")
-- Civ VI's own AI makes no plans for that seat, and keeps those of every other.
assert(#g.hooks.plays == 1 and g.hooks.plays[1](1) == true and g.hooks.plays[1](2) == false and g.hooks.plays[1](0) == false,
	"only the engine's seats are let off")
do
	local h = game(); h.toFirst(); assert(h.cleared == nil)
	h.close(1); h.open(2); h.close(2); h.open(3); assert(h.cleared == 1, "what the scripts threw away is cleared after a rival")
	h.memory = 190; h.close(3); h.open(0); h.close(0); h.open(1)
	assert(h.cleared == 1, "60 MB can wait: a clearing reads all 190")
	h.memory = 200; h.close(1); h.open(2)
	assert(h.cleared == 2 and h.memory == 130, "70 MB cannot")
end
-- The same at any size: across 2 GB, where the game's count turns negative, above it, and
-- across 4 GB, where it begins again.
for _, stays in ipairs({ 1990, 2047, 2048, 3000, 4090, 4096, 6100 }) do
	local h = game(); h.toFirst()
	local function round(memory)
		h.memory = memory
		for seat = 1, 4 do h.close(seat % 4); h.open((seat + 1) % 4) end
		return h.cleared
	end
	h.stays = 130
	repeat h.stays = math.min(h.stays + 1000, stays); round(h.stays + 100) until h.stays == stays
	h.cleared = 0
	assert(round(stays + 60) == 0, "60 MB can wait beside " .. stays)
	assert(round(stays + 70) == 1 and h.memory == stays, "70 MB cannot beside " .. stays)
	assert(round(stays - 500) == 1, "less than was kept is nothing to clear beside " .. stays)
end

-- The barbarians are player 63 and move last. The person is next, so no seat is marked: the
-- autosave of their turn is made as it opens, and would keep a marked rival as a second human.
do
	local h = game(); h.toFirst(); h.close(1)
	h.shared.Players[63] = { GetID = function() return 63 end, IsMajor = function() return false end,
		IsAlive = function() return true end, IsHuman = function() return false end, IsTurnActive = function() return h.active == 63 end }
	h.open(63); h.close(63)
	assert(h.slot[1] == 1, "nobody is marked after the barbarians: the person is next")
	h.open(0)
	assert(h.slot[1] == 1, "seat 1 is saved as a computer player")
	h.close(0)
	assert(h.slot[1] == 3, "and is marked as the person's turn ends")
end
-- Civ VI refuses to end the person's turn, and gives it back to them: the seat after it
-- is theirs to trade with again. Their next try marks it as before.
do
	local h = game(); h.open(0); h.close(0); assert(h.slot[1] == 3)
	h.active = 0; fire(h.hooks.begin); fire(h.hooks.activated, 0)
	assert(h.slot[1] == 1, "a marked seat answers no deal of theirs")
	h.close(0); h.open(1); assert(h.X.CivvisSoloOpen.seat == 1)
	-- In the middle of a rival's turn the mark is that turn's.
	fire(h.hooks.begin); assert(h.slot[1] == 3)
end

-- Windows, v13, t42 after Open Borders: the core opened seat 1 before
-- the person's LocalPlayerTurnEnd arrived. Reserve it on the core's end.
for _, setup in ipairs({ {embedded=true, lineup="mixed"}, {age=1, lineup="mixed"} }) do
	local h = game(0, setup)
	fire(h.hooks.loaded); h.open(0)
	fire(h.hooks.coreDeactivated, 2)
	assert(h.slot[1] == 1 and not h.told)
	fire(h.hooks.coreEnd)
	assert(h.slot[1] == 3 and h.told == 1, "the first rival needs its mark before the interface catches up")
	h.told = nil
	fire(h.hooks.coreDeactivated, 0)
	h.open(1); fire(h.hooks.over)
	assert(h.X.CivvisSoloOpen.seat == 1 and not h.told)
	fire(h.hooks.coreEnd); fire(h.hooks.coreDeactivated, 1)
	assert(h.slot[2] == 1 and not h.told, "the rival handles its own handoff")
	-- The usual order is still one broadcast, even with both notifications.
	h = game(0, setup)
	fire(h.hooks.loaded); h.open(0); h.close(0)
	assert(h.slot[1] == 3 and h.told == 1)
	h.told = nil; fire(h.hooks.coreEnd); fire(h.hooks.coreDeactivated, 0)
	assert(h.slot[1] == 3 and not h.told)
	h.active = 0; fire(h.hooks.begin); fire(h.hooks.activated, 0)
	assert(h.slot[1] == 1, "a refused end still hands the person their turn back")
	h.open(1); h.told = nil; fire(h.hooks.coreEnd); fire(h.hooks.coreDeactivated, 0); fire(h.hooks.over)
	assert(h.slot[1] == 1 and not h.told, "never reclaim a rival that already started as a computer")
	h = game(0, setup)
	fire(h.hooks.loaded); h.open(0); fire(h.hooks.coreDeactivated, 0)
	assert(h.slot[1] == 3 and h.told == 1, "deactivation alone still reaches the first rival")
end

-- Windows, version 21's package: End Turn pressed while Civ VI was still opening the
-- person's turn. It ended that turn and opened seat 1 in one go, before any notice of the
-- end. The seat has to have its mark by then.
for _, setup in ipairs({ {embedded=true, lineup="mixed"}, {age=1, lineup="mixed"} }) do
	local function turn(opening)
		local h = game(0, setup)
		fire(h.hooks.loaded); h.opening = opening; h.open(0); h.opening = nil
		return h
	end
	local function late(h)
		assert(h.X.CivvisSoloOpen.seat == 1 and h.human[1] == true, "the turn is ours")
		h.told = nil
		fire(h.hooks.activated, 0); fire(h.hooks.coreEnd); fire(h.hooks.over); fire(h.hooks.coreDeactivated, 0)
		assert(h.slot[1] == 3 and not h.told, "the late notices change nothing")
	end
	-- Not one frame between the press and the rival's turn.
	local h = turn(true)
	assert(h.slot[1] == 3, "marked while the turn opens")
	h.over = true; h.open(1); late(h)
	-- Once the turn is open the seat answers deals, and a frame can still see the press.
	h = turn(true)
	fire(h.hooks.activated, 0); h.frame(0.01)
	assert(h.slot[1] == 1 and h.told == 1, "a computer player from then on")
	h.told, h.over = nil, true; h.frame(0.01)
	assert(h.slot[1] == 3 and h.told == 1, "the press marks it")
	h.told = nil; h.frame(0.01)
	assert(not h.told, "once")
	h.open(1); late(h)
	-- Civ VI can refuse the end and hand the turn back.
	h = turn()
	h.over = true; h.frame(0.01); h.over = nil
	fire(h.hooks.begin); fire(h.hooks.activated, 0); h.frame(0.01)
	assert(h.slot[1] == 1, "a refused press leaves the seat to answer deals")
	-- A trade still open with it waits for the end itself, whoever proposed it.
	for _, pending in ipairs({ "1>0", "0>1" }) do
		h = turn()
		h.pending, h.over = pending, true; h.frame(0.01)
		assert(h.slot[1] == 1 and not h.told, "a press does not mark a seat with an offer open")
		h.pending, h.over = pending, nil; fire(h.hooks.begin)
		assert(h.slot[1] == 1 and not h.told, "nor does a turn handed back")
	end
end
-- A rival that is about to speak does so as the computer player it is.
do
	local h = game()
	h.X.CivvisSoloAsks = { { { to = 0, kind = "DENOUNCE", turn = 7 } } }
	h.opening = true; h.open(0)
	assert(h.slot[1] == 1, "no mark over what it says")
	-- Civ VI, 2027-01-01: 0 of 15 trade offers of the first rival came up, 27 of 27 of the others'.
	local function offering(seat)
		local g = game()
		local function offer(from) return { { to = 0, kind = "MAKE_DEAL", turn = 7, items = { { kind = "gold", from = from, amount = 5, duration = 0 } } } } end
		g.X.CivvisSoloAsks = { [seat] = offer(seat) }
		-- A mark given back while the turn opens comes too late for Civ VI.
		table.insert(g.hooks.begin, function() g.early = g.slot[seat] == 3 end)
		g.opening = true; g.open(0)
		return g
	end
	local g = offering(1)
	assert(#g.deals == 1 and not g.early and g.sessions["1>0"], "its offer comes up")
	fire(g.hooks.activated, 0); g.frame(0.01); assert(g.slot[1] == 1, "and it answers as the computer player it is")
	g = offering(3)
	assert(g.sessions["3>0"] and g.slot[1] == 3, "another rival's offer leaves the first one marked while the turn opens")
end
-- Civ VI, 2027-01-02, turn 90: it holds its notices back while a rival's offer is on the
-- screen. The end came then, and rival 1's turn with it, before any notice or frame.
do
	local function friend(seat, unopened)
		local g = game()
		g.X.CivvisSoloAsks = { [seat] = { { to = 0, kind = "DECLARE_FRIEND", turn = 7 } } }
		g.opening = true; g.open(0); g.opening = nil
		if not unopened then fire(g.hooks.activated, 0) end
		return g
	end
	local function old(g) fire(g.hooks.begin); fire(g.hooks.activated, 0) end
	local g = friend(3)
	assert(g.sessions["3>0"] and g.slot[1] == 1, "the turn is open")
	g.frame(0.01); assert(g.slot[1] == 3, "marked from the offer's first frame")
	g.told = nil; old(g); g.frame(0.01); old(g)
	assert(g.slot[1] == 3 and not g.told, "a turn handed back does not take the mark off")
	g.open(1); assert(g.human[1] == true, "ended behind the screen, and the first rival's turn is ours")
	g.told = nil; fire(g.hooks.activated, 0); fire(g.hooks.coreEnd); fire(g.hooks.over); fire(g.hooks.coreDeactivated, 0)
	g.frame(0.01); assert(g.slot[1] == 3 and not g.told, "the late notices change nothing")
	-- The screen closes just after the talk, and what was held back arrives then.
	g = friend(3); g.frame(0.01)
	g.sessions = {}; old(g); g.frame(0.01); old(g); g.frame(0.3)
	assert(g.slot[1] == 3, "still marked as the old notices come")
	g.over = true; g.frame(1); assert(g.slot[1] == 3, "and with the end on its way")
	g.over = nil; g.frame(0.3); assert(g.slot[1] == 1, "then it answers deals again")
	g.told = nil; for _ = 1, 100 do g.frame(0.1) end; assert(not g.told, "and that is all")
	-- The screen can outlast the talk, and what rival 1 still wants to say waits a turn.
	g = friend(3); g.frame(0.01); g.sessions = { ["0>9"] = 99 }
	for _ = 1, 20 do g.frame(0.1) end; assert(g.slot[1] == 3, "marked for as long as the screen is there")
	g.X.CivvisSoloAsks[1] = { { to = 0, kind = "DECLARE_FRIEND", turn = 7 } }
	old(g); assert(g.slot[1] == 3, "whatever it has for the next turn")
	-- The offer is answered before the turn is open: then that takes the mark off.
	g = friend(3, true); g.frame(0.01); g.sessions = {}; g.frame(0.6)
	assert(g.slot[1] == 3, "the turn is not open yet")
	fire(g.hooks.activated, 0); assert(g.slot[1] == 1, "now it is")
	-- One of its own talks needs a computer player, as does one the person begins.
	g = friend(3); g.frame(0.01); g.sessions["0>1"] = 91; g.frame(0.01)
	assert(g.slot[1] == 1, "no mark over a talk of its own")
	g = friend(1); g.frame(0.01); assert(g.sessions["1>0"] and g.slot[1] == 1, "its own offer")
	g = friend(3); g.frame(0.01); g.sessions = {}; g.frame(0.6)
	fire(g.hooks.said, 3, 0, { Initiator = 0, StatementType = "GREETING" }); g.sessions["0>3"] = 93; g.told = nil; g.frame(0.01)
	assert(g.slot[1] == 1 and not g.told, "the person visits a rival, and can go on to the first")
	-- No look at talks while the core works.
	g = friend(3); g.busy = 1
	local find, looks = g.shared.DiplomacyManager.FindOpenSessionID, 0
	g.shared.DiplomacyManager.FindOpenSessionID = function(...) looks = looks + 1; return find(...) end
	g.frame(0.01); assert(g.slot[1] == 1 and looks == 0, "no look while the core works"); g.busy = nil
	g.shared.DiplomacyManager.FindOpenSessionID = find
	g.frame(0.01); assert(g.slot[1] == 3, "at the first quiet frame")
	-- Nothing of it is left for the next turn.
	g.sessions = {}; g.close(0); g.open(1); g.frame(0.01); g.X.CivvisSoloOpen = nil; g.slot[1] = 1
	g.opening = true; g.open(0); g.opening = nil; fire(g.hooks.activated, 0)
	assert(g.slot[1] == 1, "the next turn opens as ever")
	-- With nothing for the person it has its mark.
	g = game(); g.X.CivvisSoloAsks = { { { to = 2, kind = "MAKE_DEAL", turn = 7, items = {} } } }
	g.opening = true; g.open(0); assert(g.slot[1] == 3, "an offer to another rival is none to the person")
end

-- A seat with something open with the person is not marked in a Firaxis rival's turn: Civ VI
-- then queues the person's answer behind the turn that waits for it.
do
	local h
	local function marked(what)
		h = game(); h.toFirst(); h.frame(0.01); what(); h.close(1); h.open(2);
		return h.slot[3] == 3;
	end
	assert(marked(function() end), "as ever")
	assert(not marked(function() h.sessions["3>0"] = 92 end), "a talk")
	assert(not marked(function() h.pending = "3>0" end) and not marked(function() h.pending = "0>3" end), "or a deal")
	-- The seat after the person is played by the engine all the same: nobody's turn is between.
	h = game(); h.X.CivvisSoloAsks = { { { to = 0, kind = "MAKE_DEAL", turn = 7, items = { { kind = "gold", from = 1, amount = 5, duration = 0 } } } } }
	h.open(0); assert(h.sessions["1>0"] ~= nil); h.close(0); assert(h.slot[1] == 3)
	-- The interface can deliver a rival's end or begin after the core
	-- has moved on. Neither may change the next seat's mark.
	h = game(0, { age = 1, lineup = "mixed" }); fire(h.hooks.loaded)
	h.localPlayer, h.pending = 3, "4>0"
	fire(h.hooks.over); assert(h.slot[4] == 1, "the pending offer still needs an answer")
	h.slot[4], h.pending = 3, nil
	fire(h.hooks.begin); assert(h.slot[4] == 3, "the next turn stays marked")
end

-- The agent sees its own seat, while the person's interface does not.
local a = g.agent
assert(a.Game.GetLocalPlayer() == 1 and a.UI.CanEndTurn() == true)
assert(a.UI.HasSentTurnComplete() == false and a.UI.GetInterfaceMode() == "selection")
assert(a.GameConfiguration.IsHotseat() == true and a.GameConfiguration.GetValue() == "shipped")
assert(g.shared.Game.GetLocalPlayer() == 0, "the person is still the local player")

-- The mark stays on while its agent plays, or Firaxis' AI plays along.
g.frame(0.01)
assert(g.slot[1] == 3, "nobody else decides for the seat while its turn is played")
assert(g.X.CivvisSoloOpen.close == nil and #g.sent == 0, "and its turn is still being played")

-- The action belongs to the seat the interface actually sees, and the
-- observer stays with the person until that seat has finished.
a.UI.RequestAction("end")
assert(#g.sent == 0, "the agent never presses the person's End Turn")
g.frame(0.01)
assert(#g.sent == 0 and g.observer == 0 and g.localPlayer == 1 and g.finished == 2)
g.frame(0.01)
assert(#g.sent == 1 and g.sent[1].as == 1 and g.localPlayer == 1 and a.CivvisSolo.person() == 0)
assert(g.slot[1] == 3, "marked as long as its turn is open, or Civ VI's own AI plays it once more")
assert(g.over == true)
g.close(1); assert(g.slot[1] == 3); g.open(2)
assert(g.localPlayer == 0 and g.observer == 0)
assert(g.X.CivvisSoloOpen == nil and g.slot[1] == 1, "the next player's turn releases the seat")
assert(a.Game.GetLocalPlayer() == 0, "and the agent stands down")
assert(a.CivvisControlConfig.OrphanSessionSeconds == math.huge, "a person may read an offer for as long as they like")
assert(g.slot[3] == 3, "seat 3 is marked during seat 2's turn")

-- The native interface sees the old player when the core changes seats.
-- Even after it catches up, wait for outstanding messages and never send
-- over a turn the game has already completed.
for _, completed in ipairs({ false, true }) do
	local h = game(); h.toFirst(); h.frame(0.01)
	h.lag = true
	h.agent.UI.RequestAction("end")
	for _ = 1, 12 do h.frame(0.1) end
	assert(h.pendingLocal == 1 and h.finished == 2 and #h.sent == 0 and h.observer == 0)
	assert(not h.cover and h.alpha == nil, "no camera changes for an unattended game")
	h.lag, h.localPlayer, h.processing = false, h.pendingLocal, true
	for _ = 1, 5 do h.frame(0.1) end
	assert(#h.sent == 0 and h.agent.CivvisSolo.person() == 0)
	h.processing, h.over = false, completed
	h.frame(0.01)
	h.sessions["1>4"] = 5
	-- The game can take seconds to start the next seat. A second
	-- operation sent now would run in the following player's turn.
	for _ = 1, 80 do h.frame(0.1) end
	assert(h.finished == 2 and h.X.CivvisSoloOpen.presses == 1 and #h.closed == 0)
	assert(h.over and #h.sent == (completed and 0 or 1))
	h.close(1)
	assert(h.localPlayer == 1 and h.slot[1] == 3)
	h.open(2)
	assert(h.localPlayer == 0 and h.slot[1] == 1)
end

-- Hand the app the local seat for a few frames. Hold the camera, keep
-- the other player's totals and input off the HUD and restore the prior
-- opacity when the interface actually returns, including on shutdown.
for _, quit in ipairs({ false, true }) do
	local h = game(0, { age = 1, lineup = "mixed" }); fire(h.hooks.loaded)
	h.toFirst(); h.frame(0.01)
	local disabled, details = {}, false
	local inputs = { "map" }
	h.shared.include = function(path)
		assert(path == "InputSupport")
		h.shared.InputContext = { World = "map", Loading = "waiting" }
	end
	h.shared.Input = { GetActiveContext = function() return inputs[#inputs] end,
		PushActiveContext = function(name) inputs[#inputs+1] = name end, PopContext = function() table.remove(inputs) end }
	h.menu = { IsHidden = function() return false end, LookUpControl = function(_, name)
		if name == "DetailsBox" then return { IsHidden = function() return details end,
			SetHide = function(_, v) details = v end } end
		return { SetDisabled = function(_, v) disabled[name] = v end }
	end }
	assert(not h.input(0, 4) and not h.cover and not h.camera)
	h.agent.UI.RequestAction("end")
	for _ = 1, 5 do h.frame(0.1) end
	assert(h.localPlayer == 1 and h.observer == 0 and h.alpha == 0 and not h.cover, "a short handoff needs no words")
	for _ = 1, 3 do h.frame(0.1) end
	assert(h.localPlayer == 1 and h.alpha == 0 and h.cover)
	assert(h.camera[1] == 11 and h.camera[2] == 3 and h.camera[3] == 0.45 and h.camera[4])
	assert(h.input(0, 4) and not h.input(0, 27))
	assert(table.concat(inputs) == "mapwaiting", "no Quick Save for another player")
	assert(details and disabled.SaveGameButton and disabled.QuickSaveButton and disabled.RetireButton
		and disabled.LoadGameButton and not disabled.ExitGameButton)
	if quit then
		h.shutdown()
	else
		inputs[#inputs+1] = "menu"
		local previous = h.X.CivvisSoloOpen
		h.close(1); h.open(2)
		h.X.CivvisSoloRelease(previous)
		assert(h.X.CivvisSoloOpen.seat == 2, "an old timeout cannot close the next seat")
		h.frame(0.01)
		assert(h.alpha < 0.05, "the HUD does not come back in the same breath")
		h.close(2); h.open(0)
		h.processing = true; h.frame(0.1); assert(h.alpha < 0.05)
		h.processing = nil; h.frame(0.1)
		assert(table.concat(inputs) == "mapwaitingmenu", "leave the menu on top")
		table.remove(inputs); h.frame(0.1)
	end
	assert(not h.cover and not details and h.alpha == 0.7 and not h.input(0, 4))
	assert(table.concat(inputs) == "map", "the person's shortcuts work again")
end

-- A person looks around their empire while a rival thinks (#11799). Only the
-- moment a rival is local stays hidden, and the HUD fades in after it.
do
	local h = game(0, { age = 1, lineup = "mixed" }); fire(h.hooks.loaded)
	local held = 0
	h.shared.include = function() h.shared.InputContext = { World = "map", Loading = "waiting" } end
	h.shared.Input = { GetActiveContext = function() return held > 0 and "waiting" or "map" end,
		PushActiveContext = function() held = held + 1 end, PopContext = function() held = held - 1 end }
	-- The person moves the map: ours to undo only while a rival is local.
	local function moves()
		h.camera = nil; fire(h.hooks.camera); return h.camera == nil
	end
	local function free() return not h.cover and not h.input(0, 4) and held == 0 and moves() end
	local function hidden() return h.alpha == 0 and held == 1 and not moves() end
	-- The seat asks for its end, and the interface sees it as the local player.
	local function handOff(id)
		h.X.CivvisSoloClose(id, "agent")
		for _ = 1, 12 do h.frame(0.1) end
		assert(h.localPlayer == id and hidden() and h.input(0, 4), "nothing of seat " .. id .. " is shown")
	end
	h.toFirst(); h.frame(0.01)
	assert(not h.cover and h.alpha == nil, "the first rival thinks in plain view")
	handOff(1)
	h.close(1); h.open(2)
	assert(h.localPlayer == 0 and h.X.CivvisSoloOpen.seat == 2)
	h.processing = true; h.frame(0.1); h.frame(0.1)
	assert(hidden(), "what the HUD shows is still seat 1's while messages are on their way")
	h.processing = nil; h.frame(0.1)
	assert(free() and h.alpha > 0 and h.alpha < 0.7, "the map and the keys are theirs at once, and the HUD fades in")
	for _ = 1, 3 do h.frame(0.1) end
	assert(free() and h.alpha == 0.7)
	for _ = 1, 20 do h.frame(0.1) end
	assert(free() and h.alpha == 0.7 and h.X.CivvisSoloOpen.close == nil, "for as long as seat 2 thinks")
	-- They have moved the map meanwhile. That is what the next handoff holds.
	h.shared.UI.GetPlotCoordFromWorld = function() return 21, 8 end
	handOff(2)
	assert(h.camera[1] == 21 and h.camera[2] == 8, "their map stays where they left it")
	-- Seat 3 is done in the middle of the fade: the HUD goes again, and
	-- comes back to what it was.
	h.close(2); h.open(3); h.frame(0.1)
	assert(h.alpha > 0 and h.alpha < 0.7)
	handOff(3)
	h.close(3); h.open(0); h.frame(0.1)
	assert(free() and h.alpha == 0.7, "their own turn waits for no fade")
	-- However the seat becomes local, nothing of it is seen.
	h.close(0); h.open(1); handOff(1); h.close(1); h.open(2); h.frame(0.1)
	assert(h.alpha > 0)
	h.localPlayer = 2; h.frame(0.1)
	assert(hidden())
end

-- The gameplay clock can open the seat before the interface can operate
-- its units. A controller tick in between must not play or end that turn.
do
	local h = game()
	h.open(0); h.close(0)
	h.active, h.human[1] = 1, true
	fire(h.hooks.started, 1)
	local a, begun = h.agent, 0
	a.Events.LocalPlayerTurnBegin.Add(function()
		assert(a.Game.GetLocalPlayer() == 1 and a.UI.CanEndTurn())
		begun = begun + 1
	end)
	assert(h.X.CivvisSoloOpen.seat == 1)
	assert(a.Game.GetLocalPlayer() ~= 1, "the core alone cannot open the agent's turn")
	fire(h.hooks.complete, 1)
	fire(h.hooks.activated, 2)
	fire(h.hooks.peek)
	assert(a.Game.GetLocalObserver() ~= 1 and not a.UI.CanEndTurn())
	a.UI.RequestAction("end")
	assert(begun == 0 and h.X.CivvisSoloOpen.close == nil)
	fire(h.hooks.activated, 1)
	assert(begun == 1)
	a.UI.RequestAction("end")
	assert(h.X.CivvisSoloOpen.close == "agent")
	h.close(1)
	assert(a.Game.GetLocalPlayer() ~= 1 and not a.UI.CanEndTurn())
end

-- View state and screen close can disagree briefly on a fresh map.
-- A missing roster entry is as inconclusive as a missing local ID.
for _, setup in ipairs({ {age=1, lineup="split"}, {embedded=true, lineup="mixed"} }) do
	local h = game(0, setup)
	local roster = h.shared.PlayerManager.GetWasEverAliveMajors
	if setup.embedded then
		h.localPlayer = nil
	else
		h.shared.PlayerManager.GetWasEverAliveMajors = function()
			local rows = roster()
			table.remove(rows, 1)
			return rows
		end
	end
	h.hooks.loaded[1]()
	assert(not h.told and h.slot[0] == 3 and not next(h.X.CivvisSoloSeats))
	h.localPlayer, h.shared.PlayerManager.GetWasEverAliveMajors = 0, roster
	h.open(0); h.close(0)
	h.hooks.loaded[2]()
	assert(h.slot[0] == 3 and h.slot[1] == 3 and not h.X.CivvisSoloSeats[0],
		"keep the person's end-turn notification while waiting for the roster")
	h.open(1)
	assert(h.X.CivvisSoloOpen.seat == 1 and h.agent.CivvisSolo.open())
end

-- A load callback can precede the local player. A saved rival can
-- still carry its temporary human mark. Wait before touching either
-- slot, even with the companion ready or an earlier game's state.
for _, set in ipairs({ {age=1, lineup="mixed"}, {embedded=true, lineup="split"} }) do
	local old = game(0, set)
	fire(old.hooks.loaded)
	old.toFirst()
	local h = game(0, set, old.X)
	h.turn, h.slot[3] = 68, 3
	for _, id in ipairs({-1, 99, 2}) do
		h.localPlayer = id -- missing, outside the roster, or a computer
		fire(h.hooks.loaded)
		assert(h.slot[0] == 3 and h.slot[3] == 3 and not h.told, "unconfirmed player changed a slot")
		assert(not h.X.CivvisSoloOpen and not next(h.X.CivvisSoloSeats), "no inherited or guessed assignment")
	end
	h.localPlayer, h.observer = 3, 0 -- a borrowed rival while the person still owns the view
	fire(h.hooks.loaded)
	assert(h.slot[0] == 3 and h.slot[3] == 3 and not h.told)
	h.localPlayer = 0
	h.open(0) -- both load events have passed, retry on LocalPlayerTurnBegin
	assert(h.slot[0] == 3 and h.slot[3] == 1 and h.told == 3, "clear only the saved rival's mark")
	assert(not h.X.CivvisSoloSeats[0] and h.X.CivvisSoloSeats[1])
	if set.embedded then assert(not h.X.CivvisSoloSeats[2]) end
	assert(not h.X.CivvisSoloOpen and not h.agent.CivvisSolo.open(), "person retains turn after reload")
	h.close(0); h.open(1)
	assert(h.X.CivvisSoloOpen.seat == 1 and h.agent.CivvisSolo.open(), "rival receives its own turn")
end

-- A local human can have the same number as an installed agent. Only a turn
-- opened for that agent should reach its LocalPlayerTurnEnd handler.
do
	local h = game(0, { age = 1, lineup = "mixed" })
	h.slot[0], h.slot[1], h.localPlayer = 1, 3, 1
	fire(h.hooks.loaded)
	local ended = 0
	h.agent.Events.LocalPlayerTurnEnd.Add(function() ended = ended + 1 end)
	h.open(1)
	assert(h.human[1] and h.shared.Game.GetLocalPlayer() == 1 and h.agent.Game.GetLocalPlayer() ~= 1, "leave the person in control")
	h.close(1)
	assert(ended == 0, "no turn of ours ended")

	h = game()
	local other = h.other(2)
	other.Events.LocalPlayerTurnEnd.Add(function() ended = ended + 1 end)
	h.agent.Events.LocalPlayerTurnEnd.Add(function() ended = ended + 1 end)
	h.toFirst()
	h.open(2) -- the core has moved on before the interface hears that seat 1 finished
	fire(h.hooks.deactivated, 1)
	assert(ended == 1, "the agent still hears its own turn end")
	fire(h.hooks.deactivated, 1)
	assert(ended == 1, "only once")
	h.close(2)
	assert(ended == 1, "the other copy never played the Firaxis turn")
end

-- What changes the game is only done by the core, once it is through with the seat's orders:
-- from the interface's thread it wrote the same lists as a core still at work, and Civ VI
-- stopped (single-20261225T001615Z t124). One End Turn at a time, however long that takes.
do
	local h = game(); h.toFirst(); h.frame(0.01)
	local finish, me, war = h.shared.UnitManager.FinishMoves, h.shared.PlayerManager.SetLocalPlayerAndObserver, nil
	h.shared.UnitManager.FinishMoves = function() assert(h.core, "not on the interface's thread"); finish() end
	h.shared.PlayerManager.SetLocalPlayerAndObserver = function(id) assert(h.core); me(id) end
	h.busy = 8
	h.agent.DiplomacyManager.RequestSession(1, 4, "DECLARE_SURPRISE_WAR")
	h.agent.UI.RequestAction("end")
	for _ = 1, 78 do h.frame(0.1); assert(#h.sent == 0 and h.finished == 0 and h.war == nil) end
	for _ = 1, 4 do h.frame(0.1) end
	assert(h.war == "1>4 surprise true" and #h.sent == 1 and h.finished == 2 and h.X.CivvisSoloOpen.presses == 1 and h.over)
	-- It takes no order for a seat whose turn is over. That seat is let go of all the same.
	h = game(); h.toFirst(); h.frame(0.01); h.shut = true
	h.agent.UI.RequestAction("end")
	for _ = 1, 40 do h.frame(0.1) end
	assert(#h.sent == 0 and h.X.CivvisSoloOpen ~= nil)
	h.active = nil
	for _ = 1, 20 do h.frame(0.1) end
	assert(h.X.CivvisSoloOpen == nil and h.slot[1] == 1 and h.finished == 0)
end

-- A refused End Turn is pressed again. A deal left waiting holds the turn for good, and
-- is turned down in a session from the other side; so is the person's, but later, for
-- they see it as a refusal.
local function frames(g, n, dt) for _ = 1, n do g.frame(dt or 0.1) end end

-- The slot broadcast can precede the game core's player change. Only a
-- current receipt shortens the first handoff. There is no wait for a lost one.
do
	local function ending()
		local h = game(0, {embedded=true, lineup="site"})
		fire(h.hooks.loaded)
		h.toFirst()
		h.agent.UI.RequestAction("end")
		h.frame(0.01)
		assert(h.slot[2] == 3 and not h.human[2] and h.X.CivvisSoloOpen.checkingMark == 2)
		return h, h.X.CivvisSoloOpen
	end
	local h, open = ending()
	h.human[2] = true
	local check = h.hooks.CivvisSoloCheckMark
	fire(check, 1, {Turn=open.turn-1, Target=2})
	fire(check, 1, {Turn=open.turn, Target=3})
	fire(check, 3, {Turn=open.turn, Target=2})
	assert(not open.markConfirmed)
	h.frame(0.01)
	assert(open.markConfirmed and not open.presses and h.localPlayer == 0 and h.finished == 0)
	h.processing = true
	frames(h, 3, 0.01)
	assert(not open.presses)
	h.processing = false
	frames(h, 2, 0.01)
	assert(h.over and open.presses == 1 and h.sent[1].as == 1)

	h, open = ending()
	h.busy, h.human[2] = 0.035, true
	frames(h, 3, 0.01)
	assert(not open.markConfirmed and not open.presses)
	h.frame(0.01)
	assert(open.markConfirmed and not open.presses)
	h.sessions["3>0"] = 90
	frames(h, 20, 0.01)
	assert(not open.checkingMark and not open.presses and h.sessions["3>0"] == 90)
	h.sessions["3>0"] = nil
	frames(h, 12, 0.01)
	assert(not open.presses, "a dialogue restores the usual delay")
	frames(h, 5, 0.01)
	assert(h.over and #h.sent == 1 and #h.closed == 0)

	for _, mode in ipairs({"old player", "old slot", "lost", "error"}) do
		h, open = ending()
		if mode ~= "old player" then h.human[2] = true end
		if mode == "old slot" then h.slot[2] = 1 end
		if mode == "lost" then h.shut = true end
		local request = h.shared.UI.RequestPlayerOperation
		if mode == "error" then h.shared.UI.RequestPlayerOperation = function() error("unavailable") end end
		h.frame(0.01)
		h.shared.UI.RequestPlayerOperation = request
		h.shut, h.human[2], h.slot[2] = nil, true, 3
		frames(h, 12, 0.01)
		assert(not open.markConfirmed and not open.presses and h.localPlayer == 0, mode)
		frames(h, 4, 0.01)
		assert(h.over and open.presses == 1 and not open.checkingMark, mode)
		fire(h.hooks.CivvisSoloCheckMark, 1, {Turn=open.turn, Target=2})
		assert(not open.markConfirmed)
	end
end

-- In a Workshop game with no app, borrow the same seat, then exercise
-- the game's real press/release path, including an invalid decision.
for _, fail in ipairs({false, true}) do
	local setting = {embedded=true, lineup="site"}
	local h = game(1, setting)
	fire(h.hooks.loaded)
	h.toFirst()
	local open, port = h.X.CivvisSoloOpen, h.agent.CivvisSolo.channel
	assert(open.seat == 1 and h.hooks.plays[1](1) and h.agent.CivvisSolo.open())
	setting.response = fail and "broken" or open.turn.."\t0\t0\n"
	port.emit("state", {turn=open.turn}, "{}")
	h.ending = true
	frames(h, 3)
	assert(port.live() and not port.ready(open.turn, 0), "paused behind the results screen")
	h.ending = nil
	h.frame(0.1)
	if fail then
		assert(open.close=="planner" and h.hooks.plays[1](1) and not h.agent.CivvisSolo.open() and not port.live())
		setting.response = open.turn.."\t0\t0\n"
	else
		assert(port.ready(open.turn, 0) == 0)
		h.agent.UI.RequestAction("end")
	end
	frames(h, 30)
	assert(h.over and #h.sent == 2 and h.slot[2] == 3)
	h.close(1)
	h.open(2)
	assert(h.slot[1] == 1 and h.localPlayer == 0)
	if fail then
		-- The next rival has its engine. This one waits for its next turn.
		local X, plays = h.X, h.hooks.plays[1]
		assert(X.CivvisSoloOpen.seat == 2 and plays(2) and not plays(1) and X.CivvisRivalsEngine == "missed turn")
		h.ports[2].emit("state", {turn=7}, "{}")
		h.frame(0.1)
		assert(not h.ports[2].ready(7, 0) and h.ports[2].live(), "draw after the board")
		h.frame(0.1)
		assert(h.ports[2].ready(7, 0) == 0 and h.ports[2].live())
		for seat = 2, 5 do
			assert(X.CivvisSoloOpen.seat == seat)
			X.CivvisSoloClose(seat, "agent")
			frames(h, 30)
			h.close(seat)
			if seat < 5 then h.open(seat + 1) end
		end
		h.turn = 8
		h.toFirst()
		assert(X.CivvisSoloOpen.seat == 1 and plays(1) and port.live() and port.whole() and h.agent.CivvisSolo.open())
		setting.response = "8\t0\t0\n"
		port.emit("state", {turn=8}, "{}")
		frames(h, 2)
		assert(port.ready(8, 0) == 0 and not port.whole())
		-- It fails again. Its next turn is an ordinary computer player's, and
		-- the turn after that is an engine's as ever.
		setting.response = "broken"
		port.emit("state", {turn=8, frame=1}, "{}")
		frames(h, 2)
		assert(X.CivvisSoloOpen.close == "planner" and not port.live())
		frames(h, 30)
		h.close(1)
		h.turn = 9
		h.toFirst()
		assert(not X.CivvisSoloOpen and h.slot[1] == 1 and not plays(1) and h.localPlayer == 0)
		assert(X.CivvisAiFixRest == ",1," and h.slot[2] == 3 and X.CivvisRivalsEngine == "missed turn")
		h.close(1); h.open(2)
		assert(X.CivvisSoloOpen.seat == 2 and plays(2) and not plays(1))
	end
	h.shutdown()
	assert(not h.X.CivvisSoloPlanner)
end

-- A pending trade can clear while the next mark settles. Retry once
-- while this rival still has its turn. Never reply on the person's behalf.
local function clearDuringHandoff(settings, pending)
	local h = game(0, settings)
	fire(h.hooks.loaded)
	h.toFirst()
	h.pending = pending
	h.agent.UI.RequestAction("end")
	h.frame(0.1)
	assert(h.slot[2] == 1 and h.pending == pending and #h.deals == 0)
	h.pending = nil
	frames(h, 2)
	assert(h.slot[2] == 3 and not h.over and not h.X.CivvisSoloOpen.presses)
	frames(h, 8)
	h.close(1); h.open(2)
	assert(h.X.CivvisSoloOpen.seat == 2 and h.hooks.plays[1](2) and #h.sent == 1)
	assert(h.X.CivvisRivalsEngine == (settings.embedded and "ready" or nil))
	assert(#h.talks == 0 and #h.deals == 0)
end
for _, pending in ipairs({"2>0", "0>2"}) do
	clearDuringHandoff({embedded=true, lineup="mixed"}, pending)
	clearDuringHandoff({app=true, age=1, lineup="mixed"}, pending)
end

-- A turn is kept while the board of the next rival is read (`holds`), and given back right
-- after: as many draws later as that took. What it notes on the open turn has a name of its
-- own. Called `held` like the time of a talk, it kept every such turn for five more seconds.
do
	local function draws(count)
		local h = game(0, {embedded=true, lineup="site"})
		fire(h.hooks.loaded)
		h.toFirst()
		local asked = 0
		h.scheduler.holds = function(open)
			assert(open == h.X.CivvisSoloOpen and open.close == "agent" and not open.quiet and open.marked == nil)
			asked = asked + 1
			return asked <= count
		end
		h.agent.UI.RequestAction("end")
		local n = 0
		while not h.over do n = n + 1; assert(n < 200, "the turn never ends"); h.frame(1 / 60) end
		return n
	end
	assert(draws(20) == draws(0) + 20 and draws(90) == draws(0) + 90)
	local own, elsewhere = {}, read(here .. "/CivvisSoloMark.lua") .. read(here .. "/CivvisSoloSeat.lua") .. read(here .. "/CivvisSolo.lua") .. read(here .. "/CivvisControlAgent.lua")
	local source = read(here .. "/CivvisSoloEmbedded.lua")
	local part = source:sub(assert(source:find("local function following", 1, true)), assert(source:find("In the person's turn a plan that was made", 1, true)))
	for name in part:gmatch("open%.(%w+)") do own[name] = true end
	own.seat, own.turn = nil, nil
	local count = 0
	for name in pairs(own) do
		count = count + 1
		assert(not elsewhere:find("open%." .. name .. "%f[^%w_]"), name .. " is somebody else's as well")
	end
	assert(count == 4)
end

-- An older named app still owns its earlier handoff protocol.
do
	local h = game(0, {app=true, legacy=true, age=1, lineup="mixed"})
	fire(h.hooks.loaded)
	h.toFirst()
	h.pending = "2>0"
	h.agent.UI.RequestAction("end")
	h.frame(0.1)
	h.pending = nil
	frames(h, 8)
	assert(h.over and h.slot[2] == 1 and h.X.CivvisAiFixRest == "," and not h.X.CivvisRivalsEngine)
end

-- A live app keeps an opponent's plans away through one unmarked turn: Civ VI
-- would hold on to them for twenty. A second in a row is an ordinary
-- computer player's, with its plans.
for _, mode in ipairs({"mixed", "split"}) do
	local h = game(0, {app=true, age=1, lineup=mode})
	fire(h.hooks.loaded)
	local X, plays = h.X, h.hooks.plays[1]
	local id, rest = mode == "split" and 3 or 2, mode == "split" and ",2,4," or ","
	h.toFirst()
	h.lenient, h.pending = true, id..">0"
	h.agent.UI.RequestAction("end")
	frames(h, 8)
	assert(h.over and #h.sent == 1 and #h.deals == 0 and h.slot[id] == 1)
	h.close(1)
	if mode == "split" then h.open(2); h.close(2); assert(not plays(2)) end
	h.open(id)
	local spares = h.hooks.spares[1]
	assert(not X.CivvisSoloOpen and X.CivvisAiFixRest == rest..id.."," and plays(id) and not spares(id))
	assert(plays(1) and not plays(0) and h.localPlayer == 0 and h.pending == id..">0")
	assert(h.slot[id+1] == (mode == "split" and 1 or 3))
	-- The next turn is missed as well, then one turn later it is missed again.
	h.turn = 8; h.open(id)
	assert(X.CivvisAiFixRest == rest..id.."," and not plays(id) and not spares(id) and not spares(1))
	h.turn = 10; h.open(id)
	assert(plays(id) and not spares(id), "one missed turn, with a good one before it")
	assert(spares(0) and (mode ~= "split" or spares(2)), "nobody of ours")
	h.pending = nil
	h.close(id); h.open(id+1)
	assert(X.CivvisAiFixRest == rest and plays(id))
	h.shutdown()
	assert(not X.CivvisSoloApp)
end

-- A "Manage Spy" Civ VI began lives on in the save and holds its Spies for good. In a
-- save without our record each Spy is replaced once, on its tile, with what it learned.
do
	local save, units, made, killed, nextId = {}, {}, 0, 0, 900
	local function spy(id, x, y, points, learned)
		local u = { kind = 7, id = id, x = x, y = y, points = points or 0, learned = learned or {} }
		function u:GetID() return self.id end
		function u:GetType() return self.kind end
		function u:GetX() return self.x end
		function u:GetY() return self.y end
		function u:GetExperience()
			return {
				GetExperiencePoints = function() return self.points end,
				HasPromotion = function(_, index) return self.learned[index] == true end,
				SetPromotion = function(_, index) self.learned[index] = true end,
				-- As in Civ VI: no further than the next level, one level per promotion.
				ChangeExperience = function(_, by)
					local level = 1; for _ in pairs(self.learned) do level = level + 1 end
					self.points = math.min(self.points + by, 15 * level * (level + 1) / 2)
				end,
			}
		end
		units[id] = u
		return u
	end
	local start = 1
	local function session()
		local h = game(0, {app=true, age=1, lineup="mixed"})
		local shared = h.shared
		shared.GameConfiguration.GetStartTurn = function() return start end
		shared.GameInfo.Units = { [3] = { UnitType = "UNIT_WARRIOR" }, [7] = { UnitType = "UNIT_SPY" } }
		local learnable = { { Index = 1, PromotionClass = "PROMOTION_CLASS_MELEE" },
			{ Index = 4, PromotionClass = "PROMOTION_CLASS_SPY" }, { Index = 5, PromotionClass = "PROMOTION_CLASS_SPY" } }
		shared.GameInfo.UnitPromotions = function()
			local i = 0
			return function() i = i + 1; return learnable[i] end
		end
		shared.UnitManager.Kill = function(unit, late)
			assert(late == false and units[unit.id] == unit); units[unit.id] = nil; killed = killed + 1
		end
		shared.UnitManager.InitUnit = function(pid, kind, x, y)
			assert(pid == 1 and kind == "UNIT_SPY"); nextId, made = nextId + 1, made + 1
			return spy(nextId, x, y)
		end
		local player = shared.Players[1]
		function player:GetID() return 1 end
		function player:GetUnits() return { Members = function() return pairs(units) end } end
		function player:GetCities() return { GetCapitalCity = function()
			return { GetX = function() return 2 end, GetY = function() return 3 end } end } end
		function player:GetProperty(key) return stored(save[key]) end
		function player:SetProperty(key, value) save[key] = value end
		fire(h.hooks.loaded)
		return h, function(turn, marked)
			h.turn, h.human[1] = turn, marked
			made, killed = 0, 0
			fire(h.hooks.started, 1)
			assert(made == killed, "one for one")
			return made
		end
	end
	-- A save of version 18: three Spies, one of them off the map, and a Warrior.
	spy(11, 8, 9, 60, { [4] = true, [5] = true }); spy(12, 8, 9); spy(13, -9999, -9999)
	spy(14, 6, 6).kind = 3
	local h, turn = session()
	assert(turn(40, true) == 3 and units[14] and not units[11] and not units[12] and not units[13])
	local seen = {}
	for id, u in pairs(units) do if id ~= 14 then seen[#seen + 1] = u.x .. ":" .. u.y .. " " .. u.points
		.. (u.learned[4] and u.learned[5] and " learned" or "") end end
	table.sort(seen)
	assert(table.concat(seen, ", ") == "2:3 0, 8:9 0, 8:9 60 learned", table.concat(seen, ", "))
	assert(turn(41, true) == 0 and turn(42, false) == 0, "once, and no more after a missed turn")
	-- One comes back from a journey under a new id: replaced as well, also after a load.
	spy(21, 5, 5)
	h, turn = session()
	assert(turn(43, true) == 1 and not units[21] and turn(44, true) == 0)
	-- The longest journey is over: from here on Spies come and go untouched.
	h, turn = session()
	assert(turn(80, true) == 0); spy(31, 5, 5); assert(turn(81, true) == 0 and units[31])
	-- Civ VI does not move them itself, not even in a rest of the engine, however long.
	h.X.CivvisSoloPlanner = { rests = function() return true end, turn = function() h.X.CivvisAiFixRest = ",1," end }
	for t = 82, 94 do
		assert(turn(t, false) == 0)
		assert(not h.hooks.plays[1](1) and not h.hooks.spares[1](1) and h.hooks.spares[1](0))
	end
	-- A new game has nothing left behind, also one that starts in a late era.
	for _, first in ipairs({ 1, 208 }) do
		save, start = {}, first
		h, turn = session()
		assert(turn(first, true) == 0 and units[31]); spy(first + 40, 4, 4)
		assert(turn(first + 1, true) == 0 and turn(first + 2, false) == 0 and units[first + 40])
	end
	-- A Spy that cannot be replaced does not stop the rival's turn.
	save, start = {}, 1
	h, turn = session()
	h.shared.UnitManager.Kill = function() error("no") end
	assert(turn(90, true) == 0 and h.X.CivvisSoloOpen and h.X.CivvisSoloOpen.seat == 1)
end

-- An expired turn must still reach End Turn without reserving a
-- second seat through the retry path.
do
	local h = game(0, {app=true, age=1, lineup="mixed"})
	fire(h.hooks.loaded)
	h.toFirst()
	h.pending = "2>0"
	h.X.CivvisSoloClose(1, "timeout")
	h.frame(0.1)
	h.pending = nil
	frames(h, 8)
	assert(h.over and h.slot[2] == 1 and #h.sent == 1 and #h.deals == 0)
end

-- A cleared offer is no permission to reserve a seat after the app stops.
do
	local set = {app=true, age=1, lineup="mixed"}
	local h = game(0, set)
	fire(h.hooks.loaded)
	h.toFirst()
	h.pending = "2>0"
	h.agent.UI.RequestAction("end")
	h.frame(0.1)
	h.pending, set.age, h.now = nil, 60, 5
	frames(h, 8)
	assert(h.over and h.slot[2] == 1 and not h.X.CivvisAiFixRest and #h.deals == 0)
	h.close(1); h.open(2)
	assert(not h.X.CivvisSoloOpen and not h.hooks.plays[1](2) and not h.X.CivvisAiFixRest)
end

-- An unresolved offer to a person leaves this rival's turn to the game.
-- Marking the next rival cannot revoke that handoff. An unrelated receipt
-- does not confirm that this seat has recovered, even on the next round.
for _, mode in ipairs({"split", "mixed"}) do
	local settings = {embedded=true, lineup=mode}
	local h = game(0, settings)
	fire(h.hooks.loaded)
	local X, plays = h.X, h.hooks.plays[1]
	local function dispatch(seat)
		local open, port = X.CivvisSoloOpen, h.ports[seat]
		assert(open.seat == seat and plays(seat))
		settings.response = open.turn.."\t0\t1\nunit\t1\tMOVE\t1\t2\n"
		-- A board read by a poll comes after the planner update.
		-- The next draw is already free to deliver its answer.
		local sent = false
		h.hooks.peek[#h.hooks.peek + 1] = function()
			if not sent then
				sent = true
				port.emit("state", {turn=open.turn}, "{}")
			end
		end
		h.frame(0.1)
		assert(sent and not port.ready(open.turn,0))
		h.frame(0.1)
		assert(port.ready(open.turn,0) == 1)
		port.emit("orders", {turn=open.turn, frame=0, source="civvis", seen=1, applied=1}, "{}")
	end
	local split = mode == "split"
	local id, rest = split and 3 or 2, split and ",2,4," or ","
	h.toFirst()
	dispatch(1)
	assert(X.CivvisRivalsEngine == "active")
	h.lenient, h.pending = true, id..">0"
	h.agent.UI.RequestAction("end")
	frames(h, 8)
	assert(h.over and #h.sent == 1 and #h.deals == 0 and h.slot[id] == 1)
	h.close(1)
	if split then h.open(2); h.close(2); assert(not plays(2)) end
	h.open(id)
	assert(X.CivvisRivalsEngine == "missed turn" and not X.CivvisSoloOpen)
	assert(X.CivvisAiFixRest == rest..id.."," and X.CivvisSoloSeats[id] and plays(id) and not h.hooks.spares[1](id))
	assert(plays(1) and not plays(0) and h.localPlayer == 0 and h.pending == id..">0")
	assert(h.slot[id+1] == (split and 1 or 3))
	h.pending = nil
	h.close(id); h.open(id+1)
	assert(X.CivvisAiFixRest == rest and plays(id))
	if not split then dispatch(id+1) end
	h.close(id+1)
	h.turn = 8
	h.toFirst()
	dispatch(1)
	assert(X.CivvisRivalsEngine == "missed turn")
	h.agent.UI.RequestAction("end")
	frames(h, 8)
	h.close(1)
	if split then h.open(2); h.close(2) end
	h.open(id)
	assert(X.CivvisRivalsEngine == "missed turn")
	dispatch(id)
	assert(X.CivvisRivalsEngine == "active" and X.CivvisAiFixRest == rest)
end

-- A real-time watchdog can run out before the frame clock catches up.
-- Release this seat through the normal handshake. The next has its engine.
do
	local h = game(0, {embedded=true, lineup="site"})
	fire(h.hooks.loaded)
	h.toFirst()
	h.now = 0; h.frame(0.01)
	-- A night asleep counts for five seconds of it.
	h.now = 30000; h.frame(0.01)
	for t = 5, 40, 5 do
		assert(h.X.CivvisSoloOpen.close == nil and h.ports[1].live(), t)
		h.now = 30000 + t; h.frame(0.01)
	end
	h.now = 30041; h.frame(0.01)
	assert(h.X.CivvisSoloOpen.close == "timeout" and h.X.CivvisRivalsEngine == "missed turn")
	assert(not h.ports[1].live() and not h.agent.CivvisSolo.open() and h.X.CivvisAiFixRest == ",1,")
	frames(h, 8)
	assert(h.over and #h.sent == 1 and h.sent[1].as == 1 and h.slot[2] == 3)
	assert(h.hooks.plays[1](1) and h.hooks.plays[1](2), "no second pass while closing")
	h.close(1); h.open(2)
	assert(h.X.CivvisSoloOpen.seat == 2 and not h.hooks.plays[1](1) and h.hooks.plays[1](2) and h.localPlayer == 0)
	assert(h.X.CivvisRivalsEngine == "missed turn" and h.ports[2].live() and not h.ports[2].whole())
end

-- A planner that stops for good says so once, in the person's own turn: not while it
-- runs, not over a rival's turn, and not again.
do
	local h = game(0, {embedded=true, lineup="site"})
	fire(h.hooks.loaded)
	h.open(0); frames(h, 20)
	assert(h.X.CivvisRivalsEngine == "ready" and h.notice == nil)
	h.close(0); h.open(1); h.frame(0.1)
	h.ports[1].emit("seat", {local_player=2}, "{}")
	assert(h.X.CivvisRivalsEngine == "wrong seat" and not h.ports[1].live())
	h.frame(0.1)
	assert(h.X.CivvisSoloOpen and h.notice == nil, "the rival's turn is still open")
	frames(h, 80)
	assert(h.over)
	for id = 1, 5 do if id > 1 then h.open(id) end; h.close(id) end
	h.turn = 8
	h.open(0); h.frame(0.1)
	assert(h.localPlayer == 0 and h.notice:find("CIVVIS stopped", 1, true) and h.notice:find("plays your opponents", 1, true) and h.notice:find("Load your save", 1, true) and not h.notice:lower():find("rival", 1, true))
	frames(h, 140); assert(h.notice)
	frames(h, 20); assert(h.notice == nil)
	h.close(0); h.open(0); frames(h, 20)
	assert(h.notice == nil, "once")
end

-- A deal of theirs still waiting at such a seat keeps them in their turn for good. It is
-- let go of, once, and nothing is asked in a turn without one.
do
	local h = game(0, { age = 1, lineup = "mixed" }); fire(h.hooks.loaded); h.open(0); frames(h, 40)
	assert(#h.talks == 0 and #h.deals == 0)
	-- Their refusal of an offer waits for a moment too, and is none of our business: neither
	-- when it is gone soon after nor when their turn ends meanwhile.
	h.pending = "0>1"; fire(h.hooks.begin); frames(h, 10); h.pending = nil; frames(h, 40); assert(#h.talks == 0)
	h.pending = "0>1"; fire(h.hooks.begin); frames(h, 10); h.active = 9; frames(h, 40); assert(#h.talks == 0 and #h.deals == 0)
	h.pending = "0>1"; h.active = 0; h.close(0); h.active = 0; fire(h.hooks.begin); fire(h.hooks.begin); frames(h, 60)
	assert(h.pending == nil and #h.talks == 1 and h.talks[1] == "0>1 MAKE_DEAL", h.talks[1])
	assert(#h.deals == 1 and next(h.sessions) == nil, "and the talk is closed again")
end
-- An offer of a seat's that never came up on the person's screen is turned down for them,
-- in their own turn and in one Civ VI's AI plays for the seat. Not while they talk to
-- somebody, not one that is gone by itself, and not before it had the time to come up.
for _, turn in ipairs({ 0, 3 }) do
	local h = game(0, { age = 1, lineup = "mixed" }); fire(h.hooks.loaded); h.open(0); frames(h, 40)
	if turn == 3 then h.pending = "3>0"; h.close(0); h.slot[3] = 1; h.open(3); assert(h.X.CivvisSoloOpen == nil) end
	h.pending = "3>0"; frames(h, 40); assert(#h.talks == 0, "it may still come up")
	h.pending = nil; frames(h, 60); assert(#h.talks == 0 and #h.deals == 0)
	h.pending = "3>0"; h.sessions["4>0"] = 90; frames(h, 90); assert(#h.talks == 0, "the person is talking")
	h.sessions = {}; frames(h, 80)
	assert(h.pending == nil and #h.talks == 1 and h.talks[1] == "0>3 MAKE_DEAL", h.talks[1])
	assert(#h.deals == 1 and h.deals[1]:find("^3>0 rejected") and next(h.sessions) == nil, h.deals[1])
end
-- The same situation after loading a controller game, where the engine's
-- seats come from SoloSeats (parity-longends-20261225T121337Z t36).
do
	local h = game(); h.open(0); h.pending = "3>0"; h.close(0)
	h.slot[3] = 1; h.open(3)
	frames(h, 80)
	assert(h.pending == nil and #h.talks == 1 and h.talks[1] == "0>3 MAKE_DEAL")
	h.pending = "4>0"; frames(h, 80)
	assert(h.pending == "4>0" and #h.talks == 1, "leave Firaxis' own rival alone")
end
-- None of these checks looks a talk or a deal up while the game core is at work: Civ VI
-- crashed in `HasPendingDeal` as a save was loading (2026-12-31T00:16:49). After half a
-- minute of it one look comes all the same, for such an offer can be what keeps it busy.
for _, why in ipairs({ "busy", "processing" }) do
	local h = game(0, { age = 1, lineup = "mixed" }); fire(h.hooks.loaded); h.open(0); frames(h, 40)
	local looks, deals, talks = 0, h.shared.DealManager.HasPendingDeal, h.shared.DiplomacyManager.FindOpenSessionID
	h.shared.DealManager.HasPendingDeal = function(...) looks = looks + 1; return deals(...) end
	h.shared.DiplomacyManager.FindOpenSessionID = function(...) looks = looks + 1; return talks(...) end
	local core = h.shared.UI
	local idle = { core.IsGameCoreBusy, core.IsProcessingMessages }
	local function work(on)
		core.IsGameCoreBusy = on and why == "busy" and function() return true end or idle[1]
		core.IsProcessingMessages = on and why == "processing" and function() return true end or idle[2]
	end
	frames(h, 20); assert(looks > 0, "they look while it rests")
	work(true); looks = 0; h.pending = "3>0"
	frames(h, 290); assert(looks == 0 and #h.talks == 0, why .. ": no look")
	-- Work that ends in time is not counted as time the offer waited.
	work(false); frames(h, 40); assert(looks > 0 and #h.talks == 0, "it may still come up")
	h.pending = nil; frames(h, 20)
	h.pending = "3>0"; work(true); frames(h, 330)
	assert(#h.talks == 1 and h.talks[1] == "0>3 MAKE_DEAL", why .. ": turned down after half a minute")
end
-- A seat of ours that Civ VI's AI played does not cost the next one its engine.
do
	local h = game(0, { age = 1, lineup = "mixed" }); fire(h.hooks.loaded); h.toFirst(); h.frame(0.01)
	h.close(1); h.slot[2] = 1; h.open(2)
	assert(h.X.CivvisSoloOpen == nil and h.slot[3] == 3, "seat 3 is marked behind it")
	h.close(2); h.open(3); assert(h.X.CivvisSoloOpen.seat == 3)
end
g = game(6); g.toFirst(); g.frame(0.01)
g.agent.UI.RequestAction("end"); frames(g, 60)
assert(#g.sent >= 7 and g.over == true and #g.deals == 0, "pressed until the game takes it")
for _, wait in ipairs({ "1>3", "3>1", "1>0" }) do
	local other = tonumber(wait:match("[03]"))
	g = game(); g.toFirst(); g.frame(0.01); g.pending = wait
	g.agent.UI.RequestAction("end"); frames(g, 30)
	assert((g.over == true) == (other ~= 0) and #g.talks == (other == 0 and 0 or 1), wait)
	frames(g, 30)
	assert(g.over == true and g.pending == nil, wait)
	assert(#g.talks == 1 and g.talks[1] == other .. ">1 MAKE_DEAL" and #g.closed == 1 and #g.deals == 1, table.concat(g.talks, ","))
end
-- One that holds nothing is left alone: no screen flashes at the person for it.
for _, wait in ipairs({ "1>0", "1>3" }) do
	g = game(); g.lenient = true; g.toFirst(); g.frame(0.01); g.pending = wait
	g.agent.UI.RequestAction("end"); for _ = 1, 40 do if g.over then break end; g.frame(0.05) end
	assert(g.over == true and #g.talks == 0)
end
-- The turn ends while it is at it: the session is closed all the same.
g = game(); g.toFirst(); g.frame(0.01); g.pending = "1>3"; g.agent.UI.RequestAction("end")
for _ = 1, 40 do if #g.talks > 0 then break end; g.frame(0.05) end
g.close(1); g.frame(0.1); assert(#g.closed == 1)

-- Two CIVVIS rivals in a row: the second stays a computer player until the first's
-- turn is played, or a deal between them waits for a person who is not there
-- (single-dev1 t38); then it is marked a moment before End Turn (single-dev5 t1).
local person = { age = 1, lineup = "mixed" }
g = game(2, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
assert(g.slot[2] == 1, "seat 2 can be traded with for all of seat 1's turn")
g.agent.UI.RequestAction("end"); g.frame(0.01)
g.frame(0.01)
assert(#g.sent == 0 and g.slot[2] == 3, "marked, and not pressed in the same breath")
g.frame(0.2); g.frame(0.01); assert(#g.sent == 1)
frames(g, 6); assert(#g.sent == 2 and g.slot[2] == 3, "refused, but the turn may still pass: it stays marked")
g.refuse = 9; g.sessions["1>2"] = 12; frames(g, 6)
assert(g.closed[1] == 12 and #g.sent == 2, "a late warning is cleared before the next attempt")
frames(g, 60)
assert(g.over == true and #g.closed == 1 and g.slot[2] == 3, "a session that came up since is closed")
assert(g.notice == nil)
-- A turn the game refuses to end for a minute: the person is told what helps, once.
for _, met in ipairs({true, false}) do
	g = game(1000, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	if not met then g.strangers = {[1]=true} end
	g.agent.UI.RequestAction("end"); while #g.sent < 119 do g.frame(0.1) end
	assert(g.notice == nil); while #g.sent < 200 do g.frame(0.1) end
	assert(g.notice:find("Load the last autosave", 1, true))
	assert((g.notice:find("Civ 1", 1, true) ~= nil) == met, "warn only names a known rival")
	if not met then assert(g.notice:find("an opponent", 1, true) and not g.notice:lower():find("rival", 1, true)) end
	g.refuse = 0; frames(g, 6); assert(g.over == true); g.close(1); g.open(2); g.frame(0.1)
	assert(g.notice == nil, "and no longer than it is so")
end
-- The game is won in the middle of its turn: nothing is pressed behind that screen, and
-- the turn goes on with the person's one more turn.
g = game(1000, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.agent.UI.RequestAction("end"); g.ending = true; frames(g, 900); assert(#g.sent == 0 and g.notice == nil)
g.ending = nil; g.refuse = 0; frames(g, 6); assert(g.over == true)
-- One Civ VI opened for it is closed only once the seat after it is marked, for that
-- can end the turn (solo-20261224T082256Z t25: three seats opened as computers').
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.sessions["1>3"] = 13; g.agent.UI.RequestAction("end")
while #g.closed == 0 do g.frame(0.05) end
assert(g.closed[1] == 13 and #g.sent == 0 and g.slot[2] == 3)
frames(g, 6); assert(g.over == true)
-- Not before the game says that it is gone, and then a tenth of a second later.
for _, lost in ipairs({ false, true }) do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	g.sessions["1>3"] = 13
	local close = g.shared.DiplomacyManager.CloseSession
	g.shared.DiplomacyManager.CloseSession = function(...) g.busy = lost and 30 or 0.25; return close(...) end
	g.agent.UI.RequestAction("end"); while #g.closed == 0 do g.frame(0.02) end
	local open, n = g.X.CivvisSoloOpen, 0
	while not open.presses and not open.asked do g.frame(0.02); n = n + 1; assert(n < 80) end
	if lost then assert(n > 20, n) else assert(n >= 16 and n <= 20 and not g.busy, n) end
end
-- A leader's screen in the middle of its turn, first meetings among them: the seat is
-- marked while it is up, or closing it would end the turn, and nothing is pressed.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); frames(g, 3); assert(g.slot[1] == 3)
g.sessions["1>0"] = 3; g.frame(0.01); assert(g.slot[1] == 3)
g.agent.UI.RequestAction("end"); frames(g, 100); assert(#g.sent == 0 and #g.closed == 0 and g.slot[1] == 3)
g.busy = 1; g.agent.CivvisSolo.shipped.DiplomacyManager.CloseSession(3)
fire(g.hooks.shut, 13) -- another pair finishes while the person's screen is still closing
frames(g, 9)
assert(g.slot[1] == 3 and not g.over, "until the game is done with it")
assert(#g.sent == 0 and g.slot[2] == 1, "a different screen must not release the seat")
frames(g, 13); assert(g.over == true and #g.sent > 0 and g.slot[1] == 3)
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.agent.UI.RequestAction("end"); g.frame(0.01); g.frame(0.2); g.close(1); g.open(2)
assert(g.X.CivvisSoloOpen.seat == 2 and g.slot[1] == 1, "and its turn is ours")

-- An agent puts something to another player inside a session, and hears at once that it
-- went out; the agent's own table is used for the next price straight after.
local function resource(side, owner)
	local item = side:AddItemOfType("resource", owner)
	item:SetAmount(1); item:SetValueType(27); item:SetSubType(1); item:SetDuration(30)
end
local function put(g, a, from, to, action, amount, goods)
	local heard = {}
	a.CivvisTrade = { sessions = { [to] = {} },
		close = function(_, other, why) a.CivvisTrade.sessions[other] = nil; heard.closed = why end }
	a.CivvisOnDiplomacyStatement = function(me, other, k)
		heard.kind = a.DiplomacyManager.GetKeyName(k.StatementType)
		a.DealManager.SendWorkingDeal(action, me, other)
		a.DiplomacyManager.CloseSession(k.SessionID)
	end
	if amount then
		a.DealManager.ClearWorkingDeal("out", from, to)
		a.DealManager.GetWorkingDeal("out", from, to):AddItemOfType("gold", from):SetAmount(amount)
		if goods then resource(a.DealManager.GetWorkingDeal("out", from, to), to) end
	end
	local talks, closed = #g.talks, #g.closed
	a.DiplomacyManager.RequestSession(from, to, "MAKE_DEAL")
	assert(heard.kind == "MAKE_DEAL" and heard.closed == "solo_asked" and #g.talks == talks and #g.closed == closed)
	if amount then
		a.DealManager.ClearWorkingDeal("out", from, to)
		a.DealManager.GetWorkingDeal("out", from, to):AddItemOfType("gold", to):SetAmount(9)
	end
end
local function offers(g, to) put(g, g.agent, 1, to, "proposed", 50, true) end
local function price(turn)
	return { turn = turn or 7, items = { { from = 1, kind = "gold", amount = 50, duration = 0 } } }
end
local function reads(a, from, to)
	if not a.DealManager.HasPendingDeal(from, to) then return nil end
	local deal = a.DealManager.GetWorkingDeal("out", from, to)
	for item in deal:Items() do return item:GetFromPlayerID() .. "x" .. item:GetAmount() .. "/" .. deal:GetItemCount() .. tostring(item:IsLocked()) end
end
-- Seat 1 ends its turn and seat 2's opens.
local function second(g)
	g.agent.UI.RequestAction("end")
	for _ = 1, 40 do if g.over then break end; g.frame(0.05) end
	assert(g.over == true and g.slot[2] == 3, "the turn goes on")
	g.sent = {}; g.close(1); g.open(2); g.frame(0.01)
end
-- To another CIVVIS rival: it waits for that rival's own engine, and nothing of it
-- reaches Civ VI, which would answer in its place.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
local two = g.other(2)
offers(g, 2); second(g)
assert(#g.deals == 0 and #g.talks == 0)
assert(g.agent.DealManager.HasPendingDeal(1, 2) and not g.agent.DealManager.HasPendingDeal(2, 1))
assert(reads(two, 1, 2) == "1x50/2nil", "seat 2 reads the terms as they were put")
-- Accepting just the Gold would take it for nothing. The offer included a resource.
two.DealManager.GetWorkingDeal("out", 2, 1):AddItemOfType("gold", 1):SetAmount(50)
put(g, two, 2, 1, "accepted")
frames(g, 12)
assert(#g.deals == 0 and #g.talks == 0, "never settle one side of a two-sided bargain")
-- Both sides agreed. The order of items on the two tables need not match.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
offers(g, 2); second(g)
resource(two.DealManager.GetWorkingDeal("out", 2, 1), 2)
two.DealManager.GetWorkingDeal("out", 2, 1):AddItemOfType("gold", 1):SetAmount(50)
put(g, two, 2, 1, "accepted")
two.DealManager.ClearWorkingDeal("out", 2, 1)
assert(#g.deals == 0 and not two.DealManager.HasPendingDeal(1, 2))
two.UI.RequestAction("end"); frames(g, 4); assert(#g.sent == 0, "End Turn waits for the deal")
frames(g, 10)
assert(g.talks[1] == "2>1 MAKE_DEAL" and table.concat(g.deals, ",") == "2>1 accepted 2x1+1x50 marked", table.concat(g.deals, ","))
assert(#g.closed == 1 and g.slot[2] == 3 and #g.sent >= 1 and table.concat(g.log):find("sent=true made=2:1", 1, true))
-- Both promises in a peace agreement have an amount of zero.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
for _, seat in ipairs({ 1, 2 }) do
	local agent = seat == 1 and g.agent or two
	local side = agent.DealManager.GetWorkingDeal("out", seat, 3 - seat)
	for _, from in ipairs({ seat, 3 - seat }) do
		local peace = side:AddItemOfType("agreement", from)
		peace:SetSubType(4); peace:SetDuration(10)
	end
	put(g, agent, seat, 3 - seat, seat == 1 and "proposed" or "accepted")
	if seat == 1 then second(g) end
end
frames(g, 12)
assert(g.deals[1] == "2>1 accepted 2x0+1x0 marked" and #g.closed == 1)
-- The target and the cause of the war both survive the second engine and the
-- game's final validation. Changing either cancels the agreement.
for _, change in ipairs({ "none", "target", "war", "validated" }) do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
	for _, seat in ipairs({ 1, 2 }) do
		local agent = seat == 1 and g.agent or two
		if seat == 2 then
			local theirs = agent.DealManager.GetWorkingDeal("out", 1, 2)
			assert(theirs:GetItemCount() == 1)
			for term in theirs:Items() do
				assert(term:GetValueType() == 0 and term:GetParameterValue("WarType") == -57)
			end
		end
		local side = agent.DealManager.GetWorkingDeal("out", seat, 3 - seat)
		local war = side:AddItemOfType("agreement", 1)
		war:SetSubType(8); war:SetDuration(30)
		war:SetValueType(seat == 2 and change == "target" and 3 or 0)
		war:SetParameterValue("WarType", seat == 2 and change == "war" and 13 or -57)
		put(g, agent, seat, 3 - seat, seat == 1 and "proposed" or "accepted")
		if seat == 1 then second(g) end
	end
	if change == "validated" then g.validate = function(items) items[1].WarType = 13 end end
	frames(g, 12)
	assert(#g.deals == (change == "none" and 1 or 0), change)
end
-- Same length, different terms, including a second copy of just one item.
-- Check both when the engine replies and after Civ VI validates the table.
for _, change in ipairs({
	function(items) items[1].amount = 51 end,
	function(items) items[1].from = 2 end,
	function(items) items[1].kind = "favor" end,
	function(items) items[1].duration = 30 end,
	function(items) items[2].value = 23 end,
	function(items) items[2].sub = 7 end,
	function(items) items[2] = items[1] end,
	function(items) table.remove(items, 2) end,
	function(items) items[3] = items[1] end,
	function(items) items[2].GetValueType = function() error("no longer readable") end end,
}) do
	for _, late in ipairs({ false, true }) do
		g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
		offers(g, 2); second(g)
		local side = two.DealManager.GetWorkingDeal("out", 2, 1)
		side:AddItemOfType("gold", 1):SetAmount(50)
		resource(side, 2)
		if late then g.validate = change else change(g.table(2, 1)) end
		put(g, two, 2, 1, "accepted")
		two.UI.RequestAction("end"); frames(g, 24)
		assert(#g.deals == 0 and g.over == true, "no transfer, and the turn continues")
		assert(#g.talks == (late and 1 or 0) and #g.talks == #g.closed, "close any session we opened")
	end
end
-- A failed native validation still leaves us responsible for closing the session.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.X.CivvisSoloMail["2:1"] = price()
g.validate = function() error("the deal is no longer available") end
put(g, g.agent, 1, 2, "accepted", 50); g.agent.UI.RequestAction("end"); frames(g, 24)
assert(#g.deals == 0 and #g.closed == 1 and g.over == true)
-- The app also installed the seat scripts for the Firaxis half of a split game.
g = game(0, { age = 1, lineup = "split" }); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 2); assert(not g.agent.DealManager.HasPendingDeal(1, 2))
g.X.CivvisSoloMail["2:1"] = price()
put(g, g.agent, 1, 2, "accepted", 50); frames(g, 12)
assert(#g.talks == 0 and #g.deals == 0, "no direct settlement with a Firaxis player")
-- Bypass the initial pending check. Acceptance must still check the offer's age.
for _, turn in ipairs({ 3, 8 }) do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	g.X.CivvisSoloMail["2:1"] = price(turn)
	put(g, g.agent, 1, 2, "accepted", 50); frames(g, 12)
	assert(#g.deals == 0 and #g.talks == 0)
end
-- The game is still moving its army: the seat stays marked until the deal is made and
-- its session closed, or the rest of its turn is lost (solo-20261224T082256Z t55, t58).
-- The same when it answers after its own End Turn.
for i, busy in ipairs({ 0.3, 2, 30, 0.3, 2, 30 }) do
	g = game(i > 3 and 1000 or 0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	if i > 3 then g.agent.UI.RequestAction("end"); g.frame(0.01) end
	g.X.CivvisSoloMail["2:1"] = price()
	put(g, g.agent, 1, 2, "accepted", 50); g.busy = busy
	local shut = false; g.hooks.shut[#g.hooks.shut + 1] = function() shut = true end
	for _ = 1, 800 do
		g.frame(0.05); assert(not g.over)
		assert(shut or busy == 30 or #g.sent == 0, "End Turn waits until the session is closed")
		assert(busy ~= 2 or not g.busy or #g.closed == 0, "closed only once the deal is made")
	end
	assert(#g.deals == 1 and #g.closed == 1 and g.slot[1] == 3 and #g.log > 0, "made, and its turn goes on")
	assert(busy > 2 or table.concat(g.log):find("made=1:2", 1, true))
	assert(i < 4 or #g.sent > 0, "and does not wait for ever")
end
-- Nothing is asked, looked up or closed while the game core works: Civ VI has crashed in
-- such look-ups, and a tenth of a second after a talk was opened then. Each step of the
-- deal waits for the core, and one long frame does not use up the time for an answer.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
local looks, atWork = 0, 0
for _, name in ipairs({ "FindOpenSessionID", "RequestSession", "CloseSession" }) do
	local old = g.shared.DiplomacyManager[name]
	g.shared.DiplomacyManager[name] = function(...)
		looks = looks + 1; if g.busy then atWork = atWork + 1 end
		return old(...)
	end
end
g.X.CivvisSoloMail["2:1"] = price(); put(g, g.agent, 1, 2, "accepted", 50)
looks, atWork = 0, 0; g.busy = 2; frames(g, 19, 0.05); assert(looks == 0 and g.busy)
g.busy = nil; frames(g, 3, 0.02); assert(#g.talks == 0, "the orders just given show a draw or two later")
g.busy = 0.5; frames(g, 9, 0.05); assert(#g.talks == 0 and atWork == 0)
g.validate = function() g.busy = 1.8 end
while #g.talks == 0 do g.frame(0.05) end
g.frame(1.5); assert(#g.deals == 1, "one slow frame is not the end of the wait")
frames(g, 4, 0.05); assert(#g.closed == 0 and g.busy); frames(g, 40, 0.05); assert(#g.closed == 1 and atWork == 0)
frames(g, 10, 0.05); assert(table.concat(g.log):find("made=1:2", 1, true))
-- With orders under way for three seconds the person's talks are not looked up either, and
-- at the end of the turn they are seen in time.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); frames(g, 3)
looks = 0
local find = g.shared.DiplomacyManager.FindOpenSessionID
g.shared.DiplomacyManager.FindOpenSessionID = function(...) looks = looks + 1; return find(...) end
g.busy = 3; frames(g, 59, 0.05); assert(looks == 0)
g.busy = 30; g.sessions["1>0"] = 3; g.agent.UI.RequestAction("end"); frames(g, 60, 0.05)
assert(looks > 0 and #g.sent == 0 and g.slot[1] == 3 and not g.over)
-- A second pair may also finish trading while our deal waits in the queue.
g = game(1000, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.agent.UI.RequestAction("end"); g.frame(0.01)
g.X.CivvisSoloMail["2:1"] = price(); put(g, g.agent, 1, 2, "accepted", 50)
g.validate = function() g.busy = 2 end
while #g.talks == 0 do g.frame(0.05) end
fire(g.hooks.enacted, 1, 2) -- an earlier trade, before this one has been sent
frames(g, 6, 0.05); assert(#g.deals == 1)
fire(g.hooks.enacted, 1, 3); fire(g.hooks.enacted, 3, 2)
frames(g, 10, 0.05); assert(#g.closed == 0, "only the trading pair can confirm a deal")
frames(g, 50, 0.05); assert(#g.closed == 1 and table.concat(g.log):find("made=1:2", 1, true))
-- DealEnacted can report the pair in either order.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.X.CivvisSoloMail["2:1"] = price(); put(g, g.agent, 1, 2, "accepted", 50)
g.validate = function() g.busy = 30 end; frames(g, 10, 0.05); assert(#g.deals == 1)
fire(g.hooks.enacted, 2, 1); frames(g, 2, 0.05); assert(#g.closed == 0, "not while the core works")
g.busy = nil; frames(g, 3, 0.05); assert(#g.closed == 1)
fire(g.hooks.shut, g.closed[1]); frames(g, 5, 0.05)
assert(table.concat(g.log):find("made=2:1", 1, true))
-- A matching deal still has to wait for its own session to close.
g = game(1000, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.agent.UI.RequestAction("end"); g.frame(0.01)
g.X.CivvisSoloMail["2:1"] = price(); put(g, g.agent, 1, 2, "accepted", 50)
local close = g.shared.DiplomacyManager.CloseSession
g.shared.DiplomacyManager.CloseSession = function(...) g.busy = 2; return close(...) end
g.hooks.shut[#g.hooks.shut + 1] = function() assert(#g.sent == 0, "End Turn waits for it") end
frames(g, 14, 0.05); assert(#g.closed == 1 and g.busy)
fire(g.hooks.shut, 13)
frames(g, 12, 0.05)
assert(#g.sent == 0 and not table.concat(g.log):find("CIVVIS_SOLO deal", 1, true), "another session closed while ours was pending")
frames(g, 36, 0.05); assert(#g.closed == 1 and g.slot[1] == 3 and not g.over)
-- It refuses, or answers with terms of its own.
for _, answer in ipairs({ "rejected", "never", "adjusted" }) do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
	offers(g, 2); second(g)
	put(g, two, 2, 1, answer, answer == "adjusted" and 70 or nil, true); frames(g, 10)
	assert(#g.deals == 0 and #g.talks == 0 and not g.agent.DealManager.HasPendingDeal(1, 2))
	assert(reads(g.agent, 2, 1) == (answer == "adjusted" and "2x70/2nil" or nil))
end
-- Nobody takes what was never offered; an offer can be taken back; one nobody answers
-- is dropped; and a rival Civ VI plays is offered nothing.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
put(g, g.agent, 1, 2, "accepted", 50); frames(g, 10); assert(#g.deals == 0)
offers(g, 2); put(g, g.agent, 1, 2, "closed"); assert(not g.agent.DealManager.HasPendingDeal(1, 2))
offers(g, 2); g.turn = 10; assert(g.agent.DealManager.HasPendingDeal(1, 2))
g.turn = 11; assert(not g.agent.DealManager.HasPendingDeal(1, 2)); g.turn = 7
offers(g, 5); frames(g, 10); assert(not g.agent.DealManager.HasPendingDeal(1, 5) and #g.deals == 0 and #g.talks == 0)
-- Gold for nothing is not offered: it warms a leader Civ VI plays, not another engine.
put(g, g.agent, 1, 2, "proposed", 50); assert(not g.agent.DealManager.HasPendingDeal(1, 2))
-- Agreed, but the Gold is spent since: no deal at other terms.
g.X.CivvisSoloMail["2:1"] = price(); g.purse = 1000
put(g, g.agent, 1, 2, "accepted", 50); g.purse = 20; frames(g, 12)
assert(#g.deals == 0 and #g.closed == 1 and g.slot[1] == 3)
-- Its engine cannot even lay them: the offer is off the table, not tried again.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.X.CivvisSoloMail["2:1"] = { turn = 7, items = {} }; g.X.CivvisSoloMail["4:1"] = { turn = 7, items = {} }
g.agent.CivvisTrade = { sessions = { [2] = {} }, close = function(_, other) g.agent.CivvisTrade.sessions[other] = nil end }
g.agent.CivvisOnDiplomacyStatement = function(_, _, k) g.agent.DiplomacyManager.CloseSession(k.SessionID) end
g.agent.DiplomacyManager.RequestSession(1, 2, "MAKE_DEAL")
assert(not g.agent.DealManager.HasPendingDeal(2, 1) and g.agent.DealManager.HasPendingDeal(4, 1))
-- The turn ended under it: nothing is left behind.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.X.CivvisSoloMail["2:1"] = price()
put(g, g.agent, 1, 2, "accepted", 50); frames(g, 5); assert(g.sessions["1>2"] == 92)
g.close(1); g.open(2); g.frame(0.01)
assert(g.sessions["1>2"] == nil)

-- A remark of Civ VI's own that waits for the person where they cannot see it:
-- wake the core, with the next seat ready. Never seen, it is closed.
for _, deaf in ipairs({ false, true }) do
	g = game(0, person); g.deaf = deaf; fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	g.sessions["1>0"], g.unheard = 90, 1
	frames(g, 30); assert(g.woken == nil, "not before the turn is played")
	g.agent.UI.RequestAction("end"); frames(g, 9); assert(g.slot[2] == 3 and #g.sent == 0)
	frames(g, 100)
	if deaf then
		assert(#g.closed == 1 and g.woken > 1 and g.woken < 12 and g.over == true)
	else
		assert(g.woken == 1 and #g.closed == 0 and #g.sent == 0, "and nobody hurries the person")
		assert(g.localPlayer == 0 and not g.cover and g.finished == 0, "the person can still answer")
		assert(g.X.CivvisSoloOpen.presses == nil, "waking it is no refused End Turn")
		g.sessions = {}; g.frame(0.1); assert(#g.sent == 0, "not in the same breath")
		frames(g, 12); assert(g.over == true)
	end
end

-- What it offers the person is said as their own turn opens, when no rival's is open.
local function theirs(g)
	g.agent.UI.RequestAction("end"); frames(g, 10); assert(g.over == true, "the rival's turn ends without a word")
	g.close(1); g.turn = (g.turn or 7) + 1
	assert(#g.deals == 0 and #g.talks == 0); g.open(0)
end
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 0); frames(g, 10); assert(#g.deals == 0)
theirs(g)
assert(#g.deals == 1 and g.deals[1] == "1>0 proposed 1x50+0x1" and g.slot[1] == 1 and #g.talks == 0,
	"at the terms it was made at, from a computer player, and the game opens the screen itself")
local pressed = #g.sent; frames(g, 400, 0.5)
assert(#g.closed == 0 and #g.deals == 1 and #g.sent == pressed, "nobody hurries the person")
fire(g.hooks.said, 4, 0); g.sessions = { ["0>1"] = 55 }; frames(g, 100)
assert(#g.closed == 0, "nor when they talk to that rival again")
-- What never comes up is closed again, but not while another leader is on the screen.
g = game(0, person); g.deaf = true; fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 0); theirs(g); assert(#g.deals == 1)
g.sessions["4>0"] = 77; fire(g.hooks.said, 4, 0); frames(g, 100); assert(#g.closed == 0)
g.sessions["4>0"] = nil; frames(g, 45); assert(#g.closed == 0); frames(g, 10); assert(#g.closed == 1)
-- Old news is not said, nor another rival's word.
for late = 0, 1 do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	offers(g, 0); g.X.CivvisSoloAsks[2] = { { to = 4, kind = "ACCEPTED", turn = 7, items = {} } }
	g.turn = 7 + late; theirs(g); assert(#g.deals == 1 - late and #g.talks == 0)
end
-- One offer a turn from everybody, and not every turn from one.
local function from(seat, turn) g.X.CivvisSoloAsks[seat] = { { to = 0, kind = "MAKE_DEAL", turn = turn,
	items = { { kind = "gold", from = seat, amount = 5, duration = 0 } } } } end
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 0); from(3, 7); theirs(g); assert(#g.deals == 1, "one was made this turn")
g.close(0); g.turn = 9; from(1, 8); g.open(0); assert(#g.deals == 1, "too soon after its last")
g.close(0); g.turn = 14; from(1, 13); g.open(0); assert(#g.deals == 2)
-- Nor one that can no longer be paid.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 0); g.purse = 20; theirs(g); assert(#g.deals == 0)
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 0); g.validate = function(items) items[1].duration = 30 end
theirs(g); assert(#g.deals == 0, "a lump sum must not reach the person as Gold per turn")
-- A denouncement always goes out, and before an offer.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 0); g.agent.DiplomacyManager.RequestSession(1, 0, "DENOUNCE")
assert(#g.talks == 0); theirs(g)
assert(g.talks[1] == "1>0 DENOUNCE" and table.concat(g.acts, ",") == "1>0 denounces", "said, and done")
-- Exercise the complete order path, including the installed agent and Solo adapter.
do
	local function controller(h)
		local function stub()
			return setmetatable({}, {
				__index = function() return stub() end, __call = function() return stub() end,
				__newindex = function() end,
			})
		end
		local agent = setmetatable({
			CivvisControlConfig = { Play = false, Hotseat = true, SoloSeat = true,
				HotseatSeat = 1, HotseatSeats = {1, 2}, HotseatSeatsNeverWar = false },
			CivvisSolo = h.agent.CivvisSolo, Players = h.shared.Players,
			DiplomacyManager = h.agent.DiplomacyManager,
			DealManager = h.agent.DealManager, DealDirection = h.shared.DealDirection,
			DealItemTypes = h.shared.DealItemTypes, DealProposalAction = h.shared.DealProposalAction,
			PlayerOperations = { PARAM_PLAYER_ONE = "one", PARAM_PLAYER_TWO = "two" },
			Game = { GetCurrentGameTurn = function() return 90 end },
			Automation = { Log = function() end }, print = function() end,
		}, { __index = function(_, k) if _G[k] ~= nil then return _G[k] end; return stub() end })
		run("CivvisControlAgent.lua", agent)
		return agent
	end
	-- No session is opened if the working deal fails validation. The
	-- person must find neither a proposal nor its unsent Gold on return.
	for _, mode in ipairs({"invalid", "interrupted", "valid"}) do
		local h = game(0, person)
		fire(h.hooks.loaded); h.toFirst(); h.frame(0.01)
		local agent = controller(h)
		local get = h.shared.DealManager.GetWorkingDeal
		h.shared.DealManager.GetWorkingDeal = function(direction, from, to)
			local d = get(direction, from, to)
			local add = d.AddItemOfType
			function d:AddItemOfType(...)
				local item = add(self, ...)
				function item:GetMaxAmount() return 500 end
				function item:IsValid() return true end
				return item
			end
			function d:IsValid() return mode == "valid" end
			return d
		end
		local checked
		h.validate = function(items)
			checked = items[1]:GetAmount()
			if mode == "interrupted" then error("validation interrupted") end
		end
		agent.Players[1].GetTreasury = function() return { GetGoldBalance = function() return 500 end } end
		local ok, why = agent.CivvisApplyOrder(agent.Players[1], 1, {
			kind = "aid_gift", subject = 0, verb = "TRIBUTE", x = 40,
		}, 90)
		assert(checked == 40 and ok == (mode == "valid"), tostring(why))
		theirs(h)
		assert(#h.table(1, 0) == 0 and #h.deals == 0, mode .. " tribute left on the table")
	end
	-- A busy diplomacy screen stopped a legal declaration on the Cree at
	-- t90 (single-20261225T040308Z). Keep the session open through the order.
	local function busyWar(target, verb, setup)
		local h = game(0, person)
		fire(h.hooks.loaded); h.toFirst(); h.frame(0.01)
		h.shared.WarTypes.FORMAL_WAR = "formal"
		local key = target .. ">1"
		h.sessions[key] = 42
		local agent = controller(h)
		if setup then setup(h, agent) end
		local ok, why = agent.CivvisApplyOrder(agent.Players[1], 1, {
			kind = "war", subject = target, verb = verb,
		}, 90)
		assert(h.sessions[key] == 42 or h.yielded == "yield_to_war")
		assert(#h.closed == 0 and #h.talks == 0)
		return ok, why, h.war
	end
	local ok, why, war = busyWar(2, "DECLARE_FORMAL_WAR")
	assert(ok and war == "1>2 formal true", tostring(why))
	-- Seat 3 could declare only Formal War on 2 from t46. At t53 the core
	-- said false for the bare check and true for the selected war type.
	ok, why, war = busyWar(2, "DECLARE_FORMAL_WAR", function(h)
		h.shared.WarTypes.FORMAL_WAR = 1941490022
		h.warPermission = function(from, to, kind, all)
			return h.core and from == 1 and to == 2 and kind == 1941490022 and all == true
		end
	end)
	assert(ok and war == "1>2 1941490022 true", "check Formal War with the same arguments used to declare it")
	ok, why, war = busyWar(2, "DECLARE_FORMAL_WAR", function(h)
		h.warPermission = function(_, _, kind) return kind == nil end
	end)
	assert(ok and not war, "a general permission cannot stand in for a refused Formal War")
	ok, why, war = busyWar(2, "DECLARE_FORMAL_WAR", function(h) h.shared.WarTypes.FORMAL_WAR = nil end)
	assert(ok and not war, "no other war when the game lacks the chosen type")
	ok, why, war = busyWar(3, "DECLARE")
	assert(ok and war == "1>3 surprise true", tostring(why))
	ok, why, war = busyWar(0, "DECLARE")
	assert(not ok and why == "session_open" and not war)
	ok, why, war = busyWar(5, "DECLARE")
	assert(not ok and why == "cannot_declare" and not war)
	ok, why, war = busyWar(2, "DECLARE", function(_, a) a.CivvisControlConfig.HotseatSeatsNeverWar = true end)
	assert(not ok and why == "hotseat_teammate" and not war)
	ok, why, war = busyWar(2, "DECLARE", function(h) h.agent.CivvisSolo.played = false end)
	assert(not ok and why == "session_open" and not war)
	ok, why, war = busyWar(2, "DECLARE", function(_, a) a.CivvisControlConfig.SoloSeat = false end)
	assert(not ok and why == "session_open" and not war)
	ok, why, war = busyWar(2, "DECLARE", function(h) h.agent.CivvisSolo.person = function() return -1 end end)
	assert(not ok and why == "session_open" and not war)
	ok, why, war = busyWar(2, "DECLARE", function(h, a)
		a.CivvisTrade.sessions[2] = {}
		a.CivvisTrade.close = function(from, to, reason)
			assert(from == 1 and to == 2)
			h.yielded = reason
			h.sessions["2>1"] = nil
		end
	end)
	assert(not ok and why == "session_open" and not war)
end


-- War is made at once, on the gameplay side, and announced last.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
local ask = g.agent.DiplomacyManager.RequestSession
ask(1, 0, "DECLARE_SURPRISE_WAR")
assert(g.war == "1>0 surprise true" and #g.talks == 0)
theirs(g); assert(g.talks[1] == "1>0 DECLARE_SURPRISE_WAR")
-- Between rivals: war with its reason, never one the game forbids, and no session for
-- what has no effect.
do
	local function declare(kind, ignored, target)
		local h = game(0, person); fire(h.hooks.loaded); h.toFirst(); h.frame(0.01)
		h.ignoreWar = ignored
		h.agent.DiplomacyManager.RequestSession(1, target or 2, kind)
		assert(h.X.CivvisSoloOpen.surprises == nil, "the attacker receives nothing")
		h.agent.UI.RequestAction("end"); h.frame(0.01); h.frame(0.2); h.close(1); h.open(2)
		assert(h.X.CivvisSoloOpen.seat == 2)
		return h.X.CivvisSoloOpen.surprises
	end
	local surprised = declare("DECLARE_SURPRISE_WAR")
	assert(surprised and surprised[1] == true, "the next seat hears a declared surprise")
	assert(declare("DECLARE_GOLDEN_AGE_WAR") == nil, "another casus belli")
	assert(declare("DECLARE_SURPRISE_WAR", true) == nil, "the game did not make war")
	assert(declare("DECLARE_SURPRISE_WAR", false, 4) == nil, "another seat's business")
end
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
ask = g.agent.DiplomacyManager.RequestSession
ask(1, 4, "DECLARE_WAR_OF_RETRIBUTION"); assert(g.war == "1>4 retribution true")
ask(1, 4, "DECLARE_GOLDEN_AGE_WAR"); assert(g.war == "1>4 golden true")
ask(1, 5, "DECLARE_SURPRISE_WAR"); assert(g.war == "1>4 golden true", "not on a friend")
ask(1, 4, "DENOUNCE"); ask(1, 5, "DENOUNCE"); frames(g, 10)
-- To be the local player in the middle of its turn would end that turn (t78, seat 5).
assert(#g.acts == 0 and (g.localPlayer or 0) == 0, "it waits for End Turn")
g.agent.UI.RequestAction("end"); frames(g, 6)
assert(#g.talks == 0 and g.X.CivvisSoloAsks == nil and table.concat(g.acts, ",") == "1>4 denounces", "never one the game forbids")
assert(table.concat(g.log):find("CIVVIS_SOLO no DENOUNCE seat=1 to=5 turn=7: too soon", 1, true), "and says why")
-- Said once, also when Civ VI refuses the first End Turns.
g = game(2, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.agent.DiplomacyManager.RequestSession(1, 4, "DENOUNCE"); g.agent.UI.RequestAction("end")
for _ = 1, 8 do g.frame(0.5) end
assert(#g.sent >= 3 and table.concat(g.acts, ",") == "1>4 denounces")
-- A friendship takes the word of the other engine, given in the last two turns; none is
-- made with a rival Civ VI plays, and the game must offer it.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
local function pact(agent, ...) local ok, why = agent.CivvisSolo.pact(...); g.work(); return ok, why end
assert(select(2, pact(g.agent, 2)) == "pact_not_welcome")
two.CivvisSolo.welcome("FROM=3,1"); two.CivvisSolo.welcome("FROM=3"); assert(not pact(g.agent, 2), "it took its word back")
two.CivvisSolo.welcome("FROM=3,1"); g.turn = 10; assert(not pact(g.agent, 2), "three turns ago")
g.turn = 9; g.noAlliance = true
assert(select(2, pact(g.agent, 2, "ALLIANCE_RESEARCH")) == "friendship_made" and g.pacts[1] == "1+2" and #g.acts == 0)
assert(select(2, pact(g.agent, 2)) == "pact_not_offered" and #g.pacts == 1, "friends already")
-- The alliance it asked for follows once the game offers it, for twelve turns.
g.agent.CivvisSolo.court(); g.work(); assert(#g.pacts == 1)
two.CivvisSolo.welcome("FROM=1"); g.turn = 11; g.noAlliance = nil
g.agent.CivvisSolo.court(); g.work(); assert(g.pacts[2] == "1+2 0" and #g.pacts == 2)
g.agent.CivvisSolo.court(); g.work(); assert(#g.pacts == 2, "once")
g.X.CivvisSoloWelcome[5] = { turn = 11, from = { [1] = true } }
assert(select(2, pact(g.agent, 5)) == "pact_not_offered")
g.agent.CivvisSolo.courting[2] = { alliance = "ALLIANCE_RESEARCH", turn = 11 }; g.turn = 24
g.agent.CivvisSolo.court(); assert(next(g.agent.CivvisSolo.courting) == nil)
g.war = "1>2 SURPRISE_WAR true"; g.agent.UI.RequestPlayerOperation(1, "script", { OnStart = "CivvisSoloPact", Target = 2 }); g.work()
assert(#g.pacts == 2, "nor with an enemy")
-- The person is asked on the leader's screen. After a no the rival waits fifteen turns, then
-- thirty; a question that another rival's offer kept away was never put.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
local function woo(turn)
	g.close(0); g.turn = turn; g.X.CivvisSoloOpen = { seat = 1, turn = turn }
	local ok, why = g.agent.CivvisSolo.befriend(0); g.X.CivvisSoloOpen = nil; g.open(0); return ok, why
end
g.met = 4
assert(select(2, woo(8)) == "friendship_not_ready" and #g.talks == 0, "friendship after only four turns of contact")
g.met, g.mood = 0, 2
assert(not woo(8) and #g.talks == 0, "Neutral is not Friendly")
g.mood = 1
g.X.CivvisSoloWooed = { [2] = {turn = 4, times = 1} }
assert(select(2, woo(8)) == "friendship_cooldown" and #g.talks == 0)
g.X.CivvisSoloWooed[2].turn = 3
assert(woo(8) and #g.talks == 1 and g.talks[1] == "1>0 DECLARE_FRIEND" and #g.pacts == 0 and #g.acts == 0)
assert(select(2, woo(22)) == "friendship_cooldown" and woo(23) and #g.talks == 2)
assert(select(2, woo(52)) == "friendship_cooldown" and woo(53) and #g.talks == 3)
g.pacts[1], g.befriended = "1+0", { ["1+0"] = 54 }
assert(select(2, woo(60)) == "friendship_not_offered" and #g.talks == 3)
g.pacts = {}; assert(woo(76) and #g.talks == 4, "a friendship that ran out begins anew")
assert(select(2, woo(90)) == "friendship_cooldown" and woo(91))
-- One that never came up on the screen was not asked.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); g.deaf = true
assert(woo(8) and #g.talks == 1 and (g.X.CivvisSoloWooed or {})[1] == nil); g.unheard, g.deaf = nil, nil
assert(woo(20) and #g.talks == 2 and g.X.CivvisSoloWooed[1].times == 1)
-- A reload can be the very next turn. Only the saved game properties
-- survive a fresh session, and only the game thread can write them.
do
	local function loadTurn(turn, properties)
		g = game(0, person)
		g.turn = turn
		for id, player in pairs(g.shared.Players) do
			function player:GetProperty(key) return stored(properties[id .. "/" .. key]) end
			function player:SetProperty(key, value)
				assert(g.core, "no game writes on the UI thread")
				properties[id .. "/" .. key] = value
			end
		end
		fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	end
	local function anotherAsks(turn)
		g.turn, g.X.CivvisSoloOpen = turn, { seat = 2, turn = turn }
		local ok, why = g.other(2).CivvisSolo.befriend(0)
		g.X.CivvisSoloOpen = nil
		return ok, why
	end
	local save = {}
	loadTurn(8, save)
	assert(woo(8) and #g.talks == 1)
	loadTurn(9, save)
	assert(select(2, woo(9)) == "friendship_cooldown" and #g.talks == 0, "reload lost the first refusal")
	assert(select(2, anotherAsks(12)) == "friendship_cooldown", "a different leader waits too")
	assert(select(2, woo(22)) == "friendship_cooldown" and woo(23) and #g.talks == 1)
	loadTurn(24, save)
	assert(select(2, woo(52)) == "friendship_cooldown" and woo(53), "reload lost the second refusal")
	loadTurn(54, save)
	g.befriended = { ["1+0"] = 54 }
	assert(woo(76) and g.X.CivvisSoloWooed[1].times == 1, "accepted friendship resets the count")
	loadTurn(10, save)
	assert(woo(10) and g.X.CivvisSoloWooed[1].times == 1, "ignore a date from the future")
	loadTurn(9, {})
	assert(woo(9), "no history in an older save")
	loadTurn(9, {["0/CivvisSoloFriend1_1"] = "8|0", ["0/CivvisSoloFriend1_2"] = "missing",
		["0/CivvisSoloFriend1_3"] = "8|99", ["3/CivvisSoloFriend1_1"] = "8|1"})
	assert(woo(9), "malformed data and another player's history do not veto a request")
	local unheard = {}
	loadTurn(8, unheard); g.deaf = true
	assert(woo(8) and #g.talks == 1)
	loadTurn(9, unheard)
	assert(woo(9) and g.X.CivvisSoloWooed[1].times == 1, "a suppressed request never starts a wait")
	-- Saying yes resets one leader's refusal count, but nobody else
	-- should ask immediately afterwards.
	loadTurn(8, {})
	assert(woo(8))
	g.pacts[1], g.befriended = "1+0", { ["1+0"] = 8 }
	assert(select(2, woo(9)) == "friendship_not_offered")
	assert(select(2, anotherAsks(9)) == "friendship_cooldown", "another request just after saying yes")
	assert(anotherAsks(13), "the next leader can ask after five turns")
	loadTurn(15, {})
	g.shared.UI.RequestPlayerOperation = function() error("game shutting down") end
	assert(woo(15) and not woo(16), "failed persistence does not erase this session's wait")
end
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
offers(g, 0); g.X.CivvisSoloAsks[3] = { { to = 0, kind = "DECLARE_FRIEND", turn = 7 } }
theirs(g); assert(#g.deals == 1 and #g.talks == 0 and (g.X.CivvisSoloWooed or {})[3] == nil)
-- The next game of the same evening: nothing asked for in the last one counts in it, and
-- the first turn says and closes nothing for a rival of that one, even if it begins
-- before the interface has loaded.
local last = game(0, person); fire(last.hooks.loaded); last.toFirst()
last.agent.CivvisSolo.welcome("FROM=2")
last.X.CivvisSoloAsks = { [1] = { { to = 0, kind = "DENOUNCE", turn = 40 } } }
g = game(0, person, last.X); g.turn = 1
g.open(0); g.frame(0.01)
assert(#g.talks == 0 and g.told == nil and g.X.CivvisSoloOpen == nil)
g.turn = 7; fire(g.hooks.loaded); two = g.other(2); g.close(0); g.open(1); g.frame(0.01)
g.agent.UI.RequestAction("end"); frames(g, 6); g.close(1); g.open(2); g.frame(0.01)
assert(select(2, two.CivvisSolo.pact(1)) == "pact_not_welcome", "seat 1 of this game has given no word")
two.UI.RequestAction("end"); frames(g, 6)
assert(#g.acts == 0 and #g.talks == 0)
-- The person may take as long as they like over a leader's screen, but one with nothing
-- left on it to press is closed.
g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
g.agent.UI.RequestAction("end"); g.sessions["3>0"] = 61
for _ = 1, 60 do g.frame(0.5) end
assert(#g.closed == 0 and g.over ~= true, "they are reading")
g.blank = true
for _ = 1, 8 do g.frame(0.5) end
assert(#g.closed == 0, "their answer may still be on its way")
for _ = 1, 8 do g.frame(0.5) end
assert(g.closed[1] == 61 and g.over == true)
-- With nobody in the seat its screen closes by itself.
g = game(); g.toFirst(); g.frame(0.01); g.sessions["1>0"] = 40
g.agent.UI.RequestAction("end")
for _ = 1, 16 do g.frame(0.5) end
assert(g.closed[1] == 40 and g.over == true)

-- An abandoned deal is closed first, never in the same frame as End Turn.
g = game(); g.toFirst(); g.frame(0.01)
g.sessions["1>4"] = 44
g.agent.UI.RequestAction("end")
for _ = 1, 40 do
	local before = #g.closed
	g.frame(0.5)
	assert(#g.closed == before or #g.sent == 0, "closing a deal and End Turn never share a frame")
end
assert(#g.closed == 1 and g.closed[1] == 44 and #g.sent > 0)

-- A seat nobody plays is closed for it, so the person's game goes on.
g = game(); g.toFirst()
for t = 0, 45 do
	g.now = t; g.frame(0.01)
	assert(g.X.CivvisSoloOpen.close == nil, t)
end
g.now = 46; g.frame(0.01)
assert(g.X.CivvisSoloOpen.close == "timeout")

-- A rival has won in its own turn, and the person looks at the end of the game for two
-- minutes before they play on. That is not the seat's waiting.
g = game(); g.toFirst()
for t = 0, 30 do g.now = t; g.frame(0.01) end
g.ending = true
for t = 31, 150 do g.now = t; g.frame(0.01) end
g.ending = nil
for t = 151, 195 do
	g.now = t; g.frame(0.01)
	assert(g.X.CivvisSoloOpen.close == nil, t)
end
g.now = 197; g.frame(0.01)
assert(g.X.CivvisSoloOpen.close == "timeout", "and a seat nobody plays is closed all the same")

-- The agent that ends its turn hears that no unit is to be parked any more this turn.
g = game(); g.toFirst(); g.agent.CivvisQueue = {}
g.agent.UI.RequestAction("other")
assert(g.agent.CivvisQueue.handedOverTurn == nil)
g.agent.UI.RequestAction("end")
assert(g.X.CivvisSoloOpen.close == "agent" and g.agent.CivvisQueue.handedOverTurn == g.agent.Game.GetCurrentGameTurn())

-- A fight nobody watches releases its strike.
g = game(); g.toFirst()
local done, killed = nil, nil
g.agent.CivvisFrames = { pendingStrikes = { [9] = { player = 1, unit = 70, turn = 7, x = 3, y = 4 } },
	finishStrike = function(ticket) done = ticket end,
	releaseKilledTarget = function(t, x, y) killed = t .. ":" .. x .. "," .. y end }
fire(g.hooks.fought, 2, 70, 4, 5); fire(g.hooks.fought, 1, 70, 4, 5)
for _ = 1, 5 do g.frame(0.02) end
assert(done == 9 and killed == "7:3,4" and g.agent.CivvisFrames.wakeHeld == true)
-- The interface can still find a unit that was just killed. The core says that it is dead,
-- so a second shot at its plot is not waited for, whoever struck the blow.
for _, case in ipairs({
	{ name = "a late death", unit = 70, death = "IsDelayedDeath", done = 9, killed = "7:3,4" },
	{ name = "a melee unit's kill", unit = 71, death = "IsDead", killed = "7:5,6" },
	{ name = "a wounded unit", unit = 70, done = 9 },
}) do
	g = game(); g.toFirst(); done, killed = nil, nil
	local victim = { IsDead = function() return case.death == "IsDead" end, IsDelayedDeath = function() return case.death == "IsDelayedDeath" end,
		GetX = function() return 5 end, GetY = function() return 6 end }
	g.found = function(owner, id) assert(owner == 4 and id == 5); return victim end
	g.agent.CivvisFrames = { pendingStrikes = { [9] = { player = 1, unit = 70, turn = 7, x = 3, y = 4 } },
		finishStrike = function(ticket) done = ticket end,
		releaseKilledTarget = function(t, x, y) killed = t .. ":" .. x .. "," .. y end }
	fire(g.hooks.fought, 1, case.unit, 4, 5)
	for _ = 1, 5 do g.frame(0.02) end
	assert(done == case.done and killed == case.killed, case.name)
end
g = game(); g.toFirst()
g.agent.CivvisFrames = { pendingStrikes = {}, finishStrike = function(ticket) done = ticket end,
	releaseKilledTarget = function(t, x, y) killed = t .. ":" .. x .. "," .. y end }
-- A final adjacent city blow has one district as its target. A delayed
-- shot from the same attacker, even on that plot, is not that receipt.
done, killed = nil, nil
g.agent.CivvisFrames.pendingStrikes[9] = { player = 1, unit = 70, turn = 7, x = 3, y = 4,
	city_blow_at = 1, city_owner = 4, city_district = 327682 }
g.turn = 6
fire(g.hooks.fought, 1, 70, 4, -1, -1, 327682)
g.turn = 7
fire(g.hooks.fought, 1, 70, 4, 5)
fire(g.hooks.fought, 1, 70, 4, -1, -1, 327683)
fire(g.hooks.fought, 1, 70, 3, -1, -1, 327682)
for _ = 1, 5 do g.frame(0.02) end
assert(not done and not killed, "unrelated combat released the city attack")
fire(g.hooks.fought, 1, 70, 4, -1, -1, 327682)
for _ = 1, 5 do g.frame(0.02) end
assert(done == 9 and not killed, "a district fight settles its own attack only")

-- Use exactly the assignments chosen by the Workshop item. An older
-- companion, missing gameplay hook or incomplete table keeps every rival
-- with the standalone mod.
do
    local function deal(named, read, extra)
        local h = game(0, { age = 1, lineup = "site", liveRules = extra })
        h.shared.CivvisControlConfig.SoloRoster = true
        h.shared.CivvisControlConfig.SoloNamed = named
        h.X.CivvisRivalsSite = read
        fire(h.hooks.loaded)
        return next(h.X.CivvisSoloSeats), table.concat(h.log)
    end
    local function all() return "1=holy,2=foundry,3=jack,4=tourist,5=siege" end
    local seat, log = deal(true, all)
    assert(seat and log:find('"site_agents":{"1":"holy","2":"foundry","3":"jack","4":"tourist","5":"siege"}', 1, true), log)
    assert(not log:find('"live_rules"', 1, true))
    for _, value in ipairs({true, 1, false, 0, "true"}) do
        local active, data = deal(true, all, value)
        assert(active and (data:find('"live_rules":true', 1, true) ~= nil) == (value == true or value == 1), data)
    end
    assert(not deal(false, all))
	local direct, output = deal(true, all, true)
	assert(direct and output:find('"lineup":"site"', 1, true), output)
	assert(not deal(false, all, true))
    assert(not deal(true, nil))
    assert(not deal(true, function() error("unavailable") end))
    assert(not deal(true, function() return "2=jack" end))
end

-- A verified package sends one complete draw to the app. A saved goal
-- carries its guard state across the boundary, even on an older named app.
do
	local function deal(mode, shared, names)
		local h = game(0, { age = 1, lineup = mode })
		local cfg = h.shared.CivvisControlConfig
		cfg.SoloNamed, cfg.SoloRoster, cfg.SoloSharedDeal = true, true, shared
		cfg.SoloSplitInvite = true
		local calls = 0
		h.shared.LuaEvents.CivvisSoloPlannerReady = function()
			calls = calls + 1
			local wanted = h.X.CivvisSoloSplitWanted
			assert(not next(h.X.CivvisSoloSeats) and wanted[1] and wanted[3] and wanted[5])
			wanted[1], wanted[3], wanted[5] = nil, nil, nil
			assert(not next(wanted), "the Firaxis half never loads an agent")
		end
		cfg.SoloDeploymentLanes = { moonshot = "science", siege = "domination", holy = "religious",
			swing = "diplomatic", jack = "civvis" }
		h.X.CivvisRivalsAgent = function(id, order)
			local seats = mode == "split" and "1,3,5" or "1,2,3,4,5"
			assert(table.concat(order, ",") == seats and names[id], id)
			return names[id], true
		end
		h.saved = "holy|moonshot|34|0"
		h.shared.Players[1].GetProperty = function(_, k) if k == "CivvisRivalsMemory1" then return h.saved end end
		h.shared.Players[1].SetProperty = function(_, k, v) if k == "CivvisRivalsMemory1" then h.saved = v end end
		fire(h.hooks.loaded)
		assert(calls == (mode == "split" and names[5] and 1 or 0) and not h.X.CivvisSoloSplitWanted)
		return h, table.concat(h.log)
	end
	for _, version in ipairs({ "legacy", "current" }) do
		local shared = version == "current" or nil
		local h, log = deal("mixed", shared, { "moonshot", "siege", "holy", "swing", "moonshot" })
		assert(log:find('"lineup":"mixed"', 1, true), log)
		assert(log:find('"complete_plans":true,"saved_plans":{"1":"moonshot","2":"siege","3":"holy","4":"swing","5":"moonshot"}', 1, true), log)
		assert(h.X.CivvisSoloPlans[1] == "moonshot")
		h.open(0); h.close(0); h.open(1)
		assert(h.saved == "holy|moonshot|34|0", h.saved)
		h, log = deal("split", shared, { "jack", [3] = "siege", [5] = "jack" })
		assert(log:find('"seats":[1,3,5],"lineup":"' .. (shared and "split" or "site") .. '"', 1, true), log)
		local key = shared and '"complete_plans":true,"saved_plans":' or '"selected_lineup":"split","site_agents":'
		assert(log:find(key .. '{"1":"jack","3":"siege","5":"jack"}', 1, true), log)
		assert(not h.X.CivvisSoloSeats[2] and not h.X.CivvisSoloSeats[4] and h.X.CivvisAiFixRest == ",2,4,")
		assert(not h.X.CivvisSoloPlans[1] and h.X.CivvisSoloPlans[3] == "siege" and not h.X.CivvisSoloPlans[2])
		h, log = deal("split", shared, { "jack", [3] = "siege" })
		assert(h.X.CivvisRivalsEngine == "missing plan" and not next(h.X.CivvisSoloSeats))
		assert(log:find("missing Workshop assignment", 1, true) and not log:find('"solo_game"', 1, true), log)
	end
end

-- A mixed save keeps its current goal in both directions across the app boundary.
do
	local h = game(0, { age = 1, lineup = "mixed", bonuses = "fair4" })
	local saved = "holy|moonshot|34|0"
	h.shared.Players[1].GetProperty = function(_, k) if k == "CivvisRivalsMemory1" then return saved end end
	h.shared.Players[1].SetProperty = function(_, k, v) if k == "CivvisRivalsMemory1" then saved = v end end
	h.shared.CivvisControlConfig.SoloRoster = true
	h.shared.CivvisControlConfig.SoloLoadCheck = true
	local loadID = string.rep("B", 32)
	local original, alias = h.shared.DB.Query
	h.shared.DB.Query = function(sql)
		if sql == "SELECT hex(randomblob(16)) AS load_id" then return {{load_id=loadID}} end
		if sql:find("^ATTACH") and sql:find("civvisplans") then alias = true; return {} end
		if alias then
			if sql == "PRAGMA database_list" then return {{name="main"},{name="civvisplans",file="/o.sqlite"}} end
			if sql:find("^DETACH") then alias = nil; return {} end
			if sql:find("civvisplans.solo_plans") and sql:find(loadID, 1, true) then return {{seat=1, plan="swing"}} end
		end
		return original(sql)
	end
	fire(h.hooks.loaded)
	assert(table.concat(h.log):find('"saved_plans":{"1":"moonshot"}', 1, true))
	assert(table.concat(h.log):find('"requested_difficulty":4,"fair_prince":true,', 1, true))
	h.open(0); h.close(0); h.open(1)
	assert(saved == "swing|swing|0|0" and not alias, saved)
end

-- A game a person set up: every computer player of "Choose AI" is CIVVIS's while its
-- program runs, and the mod's own AI stands down for them.
g = game(0, { age = 1, lineup = "mixed" }); g.slot[4] = 3
fire(g.hooks.loaded)
assert(g.slot[4] == 1, "a mark left in a save comes off")
assert(g.X.CivvisSoloSeats[1] and g.X.CivvisSoloSeats[5] and not g.X.CivvisSoloSeats[0])
assert(g.X.CivvisAiFixRest == ",")
assert(table.concat(g.log):find('"seats":[1,2,3,4,5],"lineup":"mixed","person":0', 1, true))
assert(table.concat(g.log):find('"max_turns":250,"seed":"shipped","open":["technology","religious","diplomatic","conquest","score"],"no_religion":[2]}', 1, true))
do
	local function one(row)
		return function()
			local left = true
			return function() if left then left = false; return row end end
		end
	end
	local function check(leader, info, expected)
		local tableGame = game(0, { age = 1, lineup = "mixed", leader = leader, info = info })
		fire(tableGame.hooks.loaded)
		local log = table.concat(tableGame.log)
		assert(log:find('"seed":"shipped"', 1, true))
		assert(log:find('"no_religion":[' .. expected .. ']', 1, true), leader)
	end
	local rules = {
		LeaderTraits = one({ LeaderType = "LEADER_MVEMBA", TraitType = "TRAIT_LEADER_RELIGIOUS_CONVERT" }),
		CivilizationTraits = one({ CivilizationType = "CIVILIZATION_KONGO", TraitType = "TRAIT_CIVILIZATION_NKISI" }),
		ExcludedGreatPersonClasses = one({ GreatPersonClassType = "GREAT_PERSON_CLASS_PROPHET",
			TraitType = "TRAIT_LEADER_RELIGIOUS_CONVERT" }),
	}
	check("LEADER_NZINGA_MBANDE", rules, "")
	check("LEADER_MVEMBA", rules, "2")
	check("", rules, "2")
	check("LEADER_MVEMBA", nil, "2")
	check("LEADER_NZINGA_MBANDE", nil, "")
	rules.LeaderTraits = one({ LeaderType = "LEADER_TRAJAN", TraitType = "TRAIT_LEADER_RELIGIOUS_CONVERT" })
	check("LEADER_NZINGA_MBANDE", rules, "1,3,4,5")
	rules.ExcludedGreatPersonClasses = one({ GreatPersonClassType = "GREAT_PERSON_CLASS_ENGINEER",
		TraitType = "TRAIT_LEADER_RELIGIOUS_CONVERT" })
	check("LEADER_NZINGA_MBANDE", rules, "")
	rules.ExcludedGreatPersonClasses = one({ GreatPersonClassType = "GREAT_PERSON_CLASS_PROPHET",
		TraitType = "TRAIT_CIVILIZATION_NKISI" })
	check("LEADER_NZINGA_MBANDE", rules, "2")
end
-- The built-in engine hears the same of a rival that can found no religion.
for leader, told in pairs({LEADER_MVEMBA="jack:me,jack:no-prophet,jack,jack,jack", LEADER_NZINGA_MBANDE="jack:me,jack,jack,jack,jack"}) do
	local settings = {embedded=true, lineup="mixed", leader=leader}
	local h = game(0, settings); fire(h.hooks.loaded); h.toFirst()
	local turn = h.X.CivvisSoloOpen.turn
	settings.response = turn.."\t0\t0\n"
	h.ports[1].emit("state", {turn=turn}, "{}"); frames(h, 2)
	assert(settings.asked:find('"table":"' .. told .. '"}', 1, true), settings.asked)
end
g = game(0, { age = 1, lineup = "mixed" }); g.odd = true; fire(g.hooks.loaded)
assert(table.concat(g.log):find('"max_turns":250}', 1, true), "the seats are named whatever else the game answers")
g.toFirst(); assert(g.X.CivvisSoloOpen.seat == 1)
assert(not table.concat(g.log):find("requested_difficulty"))
-- A save from before the bonus setting starts like any other (single-20261225T164154Z
-- stood still at t64: its seats were marked and the context that ends their turns hidden).
g = game(0, { age = 1, lineup = "mixed" }); fire(g.hooks.loaded)
assert(g.hidden == false and table.concat(g.log):find('"kind":"solo_game"', 1, true))
-- A later start era does not open on turn 1. The seats count from the start, and so
-- does this row, which gives the app the number their own rows go on from.
g = game(0, { age = 1, lineup = "mixed" }); g.turn = 210
g.shared.GameConfiguration.GetStartTurn = function() return 208 end
fire(g.hooks.loaded)
assert(table.concat(g.log):find('"kind":"solo_game","run":"[^"]*","turn":3,'), table.concat(g.log))
-- And a look that fails leaves no seat marked: Civ VI and the mod's own AI play on.
do
	local h = game(0, { age = 1, lineup = "mixed" })
	local config = h.shared.GameConfiguration
	local get = config.GetValue
	config.GetValue = function() error("nothing there") end
	fire(h.hooks.loaded)
	assert(h.hidden ~= false and next(h.X.CivvisSoloSeats) == nil and h.X.CivvisAiFixRest == nil)
	assert(table.concat(h.log):find("CIVVIS_SOLO start failed: ", 1, true))
	h.open(0); h.close(0); assert(h.slot[1] == 1, "nobody waits for a seat that never started")
	config.GetValue = get
	fire(h.hooks.loaded)
	assert(h.hidden == false and h.X.CivvisSoloSeats[1], "the next look finds them")
end
g = game(0, { age = 1, lineup = "split", bonuses = "fair4" }); fire(g.hooks.loaded)
assert(table.concat(g.log):find('"requested_difficulty":4,"fair_prince":true,', 1, true))
g = game(0, { age = 1, lineup = "split", bonuses = "ai4" }); fire(g.hooks.loaded)
assert(table.concat(g.log):find('"requested_difficulty":4,', 1, true))
assert(not table.concat(g.log):find("fair_prince"))
g = game(0, { age = 1, lineup = "split", bonuses = "ai1" }); fire(g.hooks.loaded)
assert(table.concat(g.log):find('"requested_difficulty":1,', 1, true))
assert(g.X.CivvisSoloSeats[1] and not g.X.CivvisSoloSeats[2] and g.X.CivvisSoloSeats[3] and g.X.CivvisAiFixRest == ",2,4,")
-- A late save still assigns seats by original order. A rival can return
-- after its last city is liberated, without reloading or redealing goals.
do
	local late = game(0, { age = 1, lineup = "split", bonuses = "ai8" })
	late.defeated[1] = true
	fire(late.hooks.loaded)
	local log = table.concat(late.log)
	assert(log:find('"seats":[1,3,5],"lineup":"split"', 1, true))
	assert(log:find('"alive_seats":[3,5]', 1, true), "a defeated rival cannot confirm a level")
	local original = late.X.CivvisSoloSeats
	late.defeated[2] = true
	fire(late.hooks.defeat, 2)
	assert(table.concat(late.log) == log, "losing a Firaxis opponent leaves the roster alone")
	late.defeated[3] = true
	fire(late.hooks.defeat, 3)
	assert(table.concat(late.log):find('"alive_seats":[5]', 1, true))
	late.defeated[5] = true
	fire(late.hooks.defeat, 5)
	assert(table.concat(late.log):find('"alive_seats":[]', 1, true))
	late.defeated[1] = false
	fire(late.hooks.restored, 1)
	assert(table.concat(late.log):find('"alive_seats":[1]', 1, true))
	late.X.CivvisSoloMark = function() end  -- another game has loaded
	late.defeated[3] = false
	fire(late.hooks.restored, 3)
	local _, games = table.concat(late.log):gsub('"kind":"solo_game"', "")
	local _, rosters = table.concat(late.log):gsub('"kind":"solo_alive"', "")
	assert(games == 1 and rosters == 3 and original == late.X.CivvisSoloSeats)
end
for _, left in ipairs({ { age = 1, lineup = "firaxis" }, { age = 1, lineup = "site", rules = "RULESET_SCENARIO_POLAND" },
		{ age = 1, lineup = "mixed", rules = "RULESET_TUTORIAL" } }) do
	g = game(0, left); fire(g.hooks.loaded); g.open(0); g.close(0)
	assert(g.slot[1] == 1 and g.hidden == nil, "the original AI's game, a scenario and the tutorial are left alone")
end

-- Without the program nothing is marked, whether it was never there, came after the
-- game loaded, or went away: Civ VI and the mod's own AI play on.
for _, age in ipairs({ false, 90 }) do
	local set = { age = age or nil, lineup = "mixed" }
	g = game(0, set); fire(g.hooks.loaded); g.open(0); g.close(0)
	assert(g.slot[1] == 1 and g.X.CivvisAiFixRest == nil and #g.log == 0)
	set.age, g.now = 1, 100
	g.open(0); g.close(0); assert(g.slot[1] == 1, "its agents were never loaded")
end
local set = { age = 1, lineup = "mixed" }
g = game(0, set); fire(g.hooks.loaded); set.age, g.now = 60, 100
local function planless(id)
	local none = false;
	for _, f in ipairs(g.hooks.plays) do none = f(id) == true or none; end
	return none;
end
assert(planless(1) and planless(5) and not planless(0), "Civ VI's AI has no plans for a seat of ours")
g.open(0); g.close(0); assert(g.slot[1] == 1 and g.X.CivvisAiFixRest == nil, "the program stopped")
assert(not planless(1) and not planless(5), "and has them again when it is to play the seat")
set.age, g.now = 1, 200
g.open(0); g.close(0); assert(g.slot[1] == 3 and planless(1), "the program is back")
g = game(); assert(planless(1) and planless(3) and not planless(2), "our own trial games name their seats")

-- With no seat to play no frame of ours runs: the game loads our context hidden.
for _, other in ipairs({ { lineup = "mixed" }, { age = 1, lineup = "firaxis" }, { age = 1, lineup = "mixed", online = true } }) do
	g = game(0, other); fire(g.hooks.loaded); fire(g.hooks.loaded); assert(g.hidden == nil)
end
g = game(0, { age = 1, lineup = "mixed" }); fire(g.hooks.loaded); assert(g.hidden == false)
g = game(); fire(g.hooks.loaded); assert(g.hidden == false, "and in our own trial games it does")

-- A test game lists the mod's own seats itself, "none" as an empty list, and the lock
-- on Civ VI keeps the program away from it: its list stands and no seat is taken.
for _, only in ipairs({ ",1,3,5,", ",," }) do
	g = game(0, { lineup = "mixed" }, { CivvisAiFixOnly = only })
	fire(g.hooks.loaded); g.open(0); g.close(0)
	assert(g.X.CivvisAiFixOnly == only and g.X.CivvisAiFixRest == nil and g.slot[1] == 1 and #g.log == 0)
end

-- A save loaded in the middle of a rival's turn: that turn is over, and the rival
-- after the person is ready when they end theirs at once.
set = { age = 1, lineup = "mixed" }
g = game(0, set); fire(g.hooks.loaded); g.toFirst()
g = game(0, set, g.X); fire(g.hooks.loaded); g.frame(0.1); g.close(0)
assert(g.X.CivvisSoloOpen == nil and g.slot[1] == 3)

-- An instant End Turn can beat both load callbacks. When the roster arrives, the
-- same handoff is still possible until the game starts another turn.
do
	local function early(opts, old)
		local h = game(0, opts or { age = 1, lineup = "split", bonuses = "ai8" }, old)
		h.open(0)
		return h
	end
	for _, lineup in ipairs({ "mixed", "split" }) do
		local reports = { { seat = 1, status = "carried" } }
		local h = early({ age = 1, lineup = lineup, bonuses = "ai8" },
			{ CivvisSoloSeats = { [1] = true }, CivvisAiFixRest = ",", CivvisHandicapReports = reports })
		h.close(0)
		assert(h.slot[1] == 1 and h.told == nil, "no marking from the last game's roster")
		fire(h.hooks.over)
		fire(h.hooks.loaded)
		assert(h.hidden == false and h.slot[1] == 3 and h.told == 1, "reserve seat 1 before its turn starts")
		h.open(1)
		local first = h.X.CivvisSoloOpen
		assert(first and first.seat == 1 and h.agent.Game.GetLocalPlayer() == 1)
		fire(h.hooks.loaded)
		assert(h.X.CivvisSoloOpen == first and h.X.CivvisHandicapReports == reports)
		local _, games = table.concat(h.log):gsub('"kind":"solo_game"', "")
		assert(games == 1 and table.concat(h.log):find('"requested_difficulty":8', 1, true))
	end
	local h = early()
	fire(h.hooks.coreEnd)
	assert(h.slot[1] == 1 and not h.told)
	fire(h.hooks.loaded)
	assert(h.slot[1] == 3 and h.told == 1, "the core's end waits for the roster too")
	h = early()
	h.close(0); fire(h.hooks.begin); fire(h.hooks.loaded)
	assert(h.slot[1] == 1, "the game returned the turn to the person")
	h.close(0); h.open(1); assert(h.X.CivvisSoloOpen.seat == 1)
	h = early()
	h.close(0); h.open(1); fire(h.hooks.loaded)
	assert(h.slot[1] == 1 and not h.X.CivvisSoloOpen, "a turn under way cannot be reserved")
	h = early()
	h.open(1); fire(h.hooks.over); fire(h.hooks.loaded)
	assert(h.slot[1] == 1, "the core already started that rival before the end notification")
	h = early()
	h.close(0)
	local roster = h.shared.PlayerManager.GetWasEverAliveMajors
	h.shared.PlayerManager.GetWasEverAliveMajors = function() error("not ready") end
	fire(h.hooks.loaded)
	assert(h.hidden ~= false and h.slot[1] == 1, "wait for a successful load")
	h.shared.PlayerManager.GetWasEverAliveMajors = roster
	fire(h.hooks.loaded)
	assert(h.hidden == false and h.slot[1] == 3, "the next load still has time to reserve it")
	h = early()
	h.defeated[1] = true
	h.close(0); fire(h.hooks.loaded)
	assert(h.slot[2] == 1 and h.slot[3] == 1, "do not bypass a living Firaxis seat")
	h.open(2); assert(h.slot[3] == 3)
	for _, opts in ipairs({ { age = 1, lineup = "firaxis" }, { age = 30, lineup = "mixed" },
			{ age = 1, lineup = "mixed", online = true } }) do
		h = early(opts)
		h.close(0); fire(h.hooks.loaded); fire(h.hooks.coreEnd)
		assert(h.slot[1] == 1 and h.told == nil)
	end
	h = early()
	h.close(0)
	local nextGame = game(0, { age = 1, lineup = "mixed" }, h.X)
	fire(h.hooks.over); fire(h.hooks.loaded); fire(nextGame.hooks.loaded); fire(h.hooks.coreEnd)
	assert(nextGame.slot[1] == 1 and h.slot[1] == 1, "a delayed event belongs to its old game")
	h = early()
	h.localPlayer = -1
	h.close(0)
	h.localPlayer = 0
	fire(h.hooks.loaded)
	assert(h.slot[1] == 1, "no person identified when the turn ended")
end

-- A companion that knows the load protocol waits for this map's answer.
-- The game seed, turn, seat and companion tag can all repeat across loads.
do
	local h = game(0, { age = 1, lineup = "mixed", bonuses = "ai8" })
	h.shared.CivvisControlConfig.SoloLoadCheck = true
	local query, calls, id = h.shared.DB.Query, 0, nil
	h.shared.DB.Query = function(sql)
		if sql ~= "SELECT hex(randomblob(16)) AS load_id" then return query(sql) end
		calls = calls + 1
		return { { load_id = id } }
	end
	fire(h.hooks.loaded)
	assert(h.hidden ~= false and not h.X.CivvisSoloLoad and not h.X.CivvisSoloSeats[1])
	local failed = calls -- the mock delivers both load callbacks together
	id = string.rep("A7", 16)
	fire(h.hooks.loaded); fire(h.hooks.loaded)
	assert(calls == failed + 1 and h.X.CivvisSoloLoad == id)
	assert(table.concat(h.log):find('"load_id":"' .. id .. '"', 1, true))
	h.toFirst(); assert(h.X.CivvisSoloOpen.seat == 1)
	local old = game(0, { age = 1, lineup = "mixed" }, h.X)
	fire(old.hooks.loaded)
	assert(not old.X.CivvisSoloLoad and not table.concat(old.log):find("load_id"))
	old.toFirst(); assert(old.X.CivvisSoloOpen.seat == 1)
end

-- A delayed update can see the new game's open turn through ExposedMembers.
-- The seat and turn numbers can even be the same in both games.
for _, settings in ipairs({ { app = true, age = 1, lineup = "mixed" }, { embedded = true, lineup = "mixed" } }) do
	local function first(shared)
		local h = game(0, settings, shared)
		fire(h.hooks.loaded)
		h.toFirst()
		h.frame(0.01)
		return h
	end
	local function tick(h, seconds)
		for t = 1, seconds do h.now = t; h.frame(1) end
	end
	local old = first()
	if settings.app then tick(old, 43) end
	local previous = old.X.CivvisSoloOpen
	local current = first(old.X)
	local open = current.X.CivvisSoloOpen
	assert(previous ~= open and previous.seat == open.seat and previous.turn == open.turn)
	local peeks = 0
	old.hooks.peek[#old.hooks.peek+1] = function() peeks = peeks + 1 end
	if settings.app then
		old.now = 46
		old.frame(3)
		assert(not open.close, "the old watchdog timed out a new turn")
		tick(current, 46)
		assert(open.close == "timeout", "the current watchdog must still close a stalled turn")
	else
		current.sessions["1>0"] = 17
		current.agent.UI.RequestAction("end")
		old.frame(0.03)
		assert(not open.marked and current.slot[2] == 1, "the old clock reserved the new game's next seat")
		current.frame(0.03)
		assert(not open.marked and current.slot[2] == 1, "the person is still talking")
		current.sessions["1>0"] = nil
		frames(current, 60)
		assert(open.marked == 2 and current.slot[2] == 3, "the current clock owns the handoff")
	end
	assert(peeks == 0, "the old clock woke a seat after reload")
end

-- A reload can keep ExposedMembers alive even when the next game uses
-- the default difficulty and no bonus script runs. Leave reports for
-- both scripts available until the old game has actually closed.
local grants = { { seat = 0, status = "applied" }, { seat = 1, status = "warriors" } }
local same = { CivvisHandicapReports = grants, CivvisHandicapRelayed = 2 }
g = game(0, set, same)
fire(g.hooks.loaded)
assert(g.X.CivvisHandicapReports == grants)
g.shutdown()
assert(same.CivvisHandicapReports == nil and same.CivvisHandicapRelayed == nil)
local after = game(0, set, same)
fire(after.hooks.loaded)
assert(after.X.CivvisHandicapReports == nil)
same.CivvisHandicapReports = { { seat = 1, status = "carried" } }
g.shutdown()
assert(same.CivvisHandicapReports[1].status == "carried", "a late shutdown belongs to the old game")
after.shutdown()
assert(same.CivvisHandicapReports == nil)

-- In Single Player, load the agent for a full seat or a seat whose roster
-- details have yet to arrive. The game mode is already known.
local seats = { [1] = { true, 1 }, [6] = { false, 1 }, [7] = { true, 2 } }
local multi, lineup, rules = false, "mixed", "RULESET_EXPANSION_2"
local asked = setmetatable({ CivilizationLevelTypes = { CIVILIZATION_LEVEL_FULL_CIV = 1 },
	GameConfiguration = { IsAnyMultiplayer = function() return multi end,
		GetValue = function(key)
			if key == "RULESET" then return rules end
			assert(key == "CIVVIS_LINEUP"); return lineup
		end },
	PlayerConfigurations = setmetatable({}, { __index = function(_, seat)
		return seats[seat] and { IsParticipant = function() return seats[seat][1] end,
			GetCivilizationLevelTypeID = function() return seats[seat][2] end } or nil end }) },
	{ __index = _G })
run("CivvisSoloLive.lua", asked)
for seat, there in pairs({ [1] = true, [6] = false, [7] = false, [8] = false }) do
	assert(asked.CivvisSoloSeated(seat) == there, seat)
end
asked.PlayerConfigurations = nil
assert(asked.CivvisSoloSeated(6) == true)
multi = true
assert(not asked.CivvisSoloSeated(1), "no Single Player agent in multiplayer, even before the roster is known")
multi, lineup = false, "firaxis"
assert(not asked.CivvisSoloSeated(1), "original AI")
lineup = "split"
assert(asked.CivvisSoloSeated(1), "CIVVIS + Firaxis still needs agents")
lineup = nil
assert(asked.CivvisSoloSeated(1), "the default without a picker")
for set, ours in pairs({ none = true, RULESET_STANDARD = true, RULESET_EXPANSION_1 = true, RULESET_TUTORIAL = false,
		RULESET_SCENARIO_VIKINGS = false, RULESET_OF_A_MOD = false }) do
	for _, picked in ipairs({ "site", "split" }) do
		rules, lineup = set ~= "none" and set or nil, picked
		assert(asked.CivvisSoloLineup() == (ours and picked or "firaxis") and asked.CivvisSoloSeated(1) == ours, set)
	end
end
-- The Workshop can find an old app database while the current control
-- seat is playing. Even the first probe must leave its orders alias free.
local function heartbeat(age, missing, windows)
	local seen, open, now = {}, {}, 1
	local path = windows and "C:/Temp/CIVVIS Play/last.sqlite" or "/last.sqlite"
	local env = setmetatable({
		CivvisControlConfig = { RequireHarness = true, OrdersDb = path, HarnessRun = "last" },
		Automation = { GetTime = function() return now end },
		DB = { Query = function(sql)
			seen[#seen + 1] = sql
			if sql == "PRAGMA database_list" then
				local file = windows and [[c:\Temp\CIVVIS Play\last.sqlite]] or path
				return { { name = "main" }, open.civvisping and { name = "civvisping", file = file } }
			end
			local alias = sql:match("^ATTACH DATABASE .+ AS (%w+)")
			if alias then
				assert(sql == "ATTACH DATABASE '" .. path .. "' AS civvisping")
				open[alias] = true
				return {}
			end
			alias = sql:match("^DETACH DATABASE (%w+)")
			if alias then open[alias] = nil; return {} end
			if missing then error("no heartbeat table") end
			if open[sql:match("FROM (%w+)%.harness")] then return { { age = age } } end
		end },
	}, { __index = _G })
	run("CivvisSoloLive.lua", env)
	for _, mode in ipairs({"foundry", "forward"}) do
		env.GameConfiguration = {GetValue = function() return mode end}
		assert(not env.CivvisSoloLive() and #seen == 0, "old app must leave the roster to AI fix")
	end
	env.CivvisControlConfig.SoloRoster = true
	local active = env.CivvisSoloLive()
	assert(next(open) == nil, "the ping left an orders database attached")
	local count = #seen
	assert(env.CivvisSoloLive() == active and #seen == count, "no second query in the same tick")
	now, age = 5, 25
	assert(not env.CivvisSoloLive() and #seen > count and next(open) == nil, "check again when the app exits")
	-- A host without a clock cannot cache a fresh beat indefinitely.
	now, age = nil, 1
	if not missing then
		assert(env.CivvisSoloLive())
		age = 25
		assert(not env.CivvisSoloLive(), "the app exited with no UI clock")
		age = 1
		for _, absent in ipairs({false, {}, { attach = true }}) do
			env.CivvisStatic = absent
			count = #seen
			assert(not env.CivvisSoloLive() and #seen == count, "no usable loader")
		end
	end
	return active
end
assert(heartbeat(1))
assert(heartbeat(1, false, true))
assert(not heartbeat(25))
assert(not heartbeat(nil))
assert(not heartbeat(1, true))
-- A successful pcall does not establish that ATTACH worked. Don't probe the
-- heartbeat table or detach a name we cannot prove we acquired.
for _, result in ipairs({ "failed", "occupied", "wrong file", "no list", "throws" }) do
	local asked, other = 0, 0
	local env = setmetatable({
		CivvisControlConfig = { RequireHarness = true, OrdersDb = "/last.sqlite", HarnessRun = "last" },
		DB = { Query = function(sql)
			if sql == "PRAGMA database_list" then
				if result == "no list" then return {} end
				if result == "throws" then error("no database list") end
				local busy = result == "occupied" or (asked > 0 and result == "wrong file")
				return { { name = "main" }, busy and { name = "CIVVISPING", file = "/Last.sqlite" } or nil }
			end
			if sql:find("^ATTACH") then asked = asked + 1; return {} end
			other = other + 1
			return { { age = 1 } }
		end },
	}, { __index = _G })
	run("CivvisSoloLive.lua", env)
	assert(not env.CivvisSoloLive() and other == 0, result)
	assert(asked == ((result == "failed" or result == "wrong file") and 1 or 0), result)
end
-- Locked deal items (MAKE_PEACE / ALLIANCE) survive mail and re-laying, and
-- dropping the lock during validation rejects the deal.
do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); local two = g.other(2)
	for _, seat in ipairs({ 1, 2 }) do
		local agent = seat == 1 and g.agent or two
		if seat == 2 then
			local incoming = agent.DealManager.GetWorkingDeal("out", 1, 2)
			for term in incoming:Items() do assert(term:IsLocked() == true, "locked flag crosses mail") end
		end
		local side = agent.DealManager.GetWorkingDeal("out", seat, 3 - seat)
		for _, from in ipairs({ seat, 3 - seat }) do
			local peace = side:AddItemOfType("agreement", from)
			peace:SetSubType(4); peace:SetDuration(10); peace:SetLocked(true)
		end
		put(g, agent, seat, 3 - seat, seat == 1 and "proposed" or "accepted")
		if seat == 1 then second(g) end
	end
	local sawLocked = 0
	g.validate = function(items)
		for _, it in ipairs(items) do if it.locked == true then sawLocked = sawLocked + 1 end end
	end
	frames(g, 12)
	assert(sawLocked == 2 and g.deals[1] == "2>1 accepted 2x0+1x0 marked", "locked peace items restored before Validate")

	-- Tampering with locked flag fails sameTerms validation.
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
	for _, seat in ipairs({ 1, 2 }) do
		local agent = seat == 1 and g.agent or two
		local side = agent.DealManager.GetWorkingDeal("out", seat, 3 - seat)
		local peace = side:AddItemOfType("agreement", seat)
		peace:SetSubType(4); peace:SetDuration(10); peace:SetLocked(true)
		put(g, agent, seat, 3 - seat, seat == 1 and "proposed" or "accepted")
		if seat == 1 then second(g) end
	end
	g.validate = function(items) items[1].locked = nil end
	frames(g, 12)
	assert(#g.deals == 0, "dropping locked flag cancels deal")
end

-- Inter-AI Delegations and Embassies go through SendAction at End Turn for
-- fellow CIVVIS rivals, while asks to the person still open their leader screen.
do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	g.agent.DiplomacyManager.RequestSession(1, 2, "DIPLOMATIC_DELEGATION")
	g.agent.DiplomacyManager.RequestSession(1, 2, "RESIDENT_EMBASSY")
	assert(#g.acts == 0 and #g.talks == 0, "inter-AI missions wait until seat is local at End Turn")
	g.agent.UI.RequestAction("end"); frames(g, 20)
	assert(table.concat(g.acts, ",") == "1>2 delegates,1>2 embassies", "both inter-AI missions sent via SendAction")

	-- To the person: never SendAction; opens the leader screen via CivvisSoloSpeak.
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	g.agent.DiplomacyManager.RequestSession(1, 0, "DIPLOMATIC_DELEGATION")
	assert(#g.acts == 0 and #g.talks == 0)
	theirs(g)
	assert(#g.acts == 0 and g.talks[1] == "1>0 DIPLOMATIC_DELEGATION", "human player answers delegation on screen")

	-- Blocked by IsDiplomaticActionValid (seat 5): neither sends nor opens a session.
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	g.agent.DiplomacyManager.RequestSession(1, 5, "DIPLOMATIC_DELEGATION")
	g.agent.UI.RequestAction("end"); frames(g, 20)
	assert(#g.acts == 0 and #g.talks == 0, "invalid delegation refused")
end

-- World Congress blocker under SoloSeat votes immediately without waiting for
-- CivvisControlAutoClose (which is never loaded in Single Player).
do
	local agentSrc = read(here .. "/CivvisControlAgent.lua")
	local wcBlock = assert(agentSrc:match('if name == "ENDTURN_BLOCKING_WORLD_CONGRESS_SESSION"(.-)local parked = UNIT_BLOCKERS'))
	assert(wcBlock:find("elseif cfg.SoloSeat == true then", 1, true), "SoloSeat casts WC ballot on first blocker cycle")
	assert(wcBlock:find('source = "solo_blocker"', 1, true), "SoloSeat WC ballot identifies its source")
end

-- Peace treaty offers to the person are never throttled by SoloOfferTurns or another
-- rival's trade offer, while delegations/embassies to the person respect offer pacing.
do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); local two = g.other(2)
	-- Seat 1 sends an ordinary trade offer to the person, consuming this turn's offer slot.
	offers(g, 0)
	-- Seat 2 is at war and sends a MAKE_PEACE deal on the very same turn; it must not be throttled.
	second(g)
	local side = two.DealManager.GetWorkingDeal("out", 2, 0)
	local peace = side:AddItemOfType("agreement", 2)
	peace:SetSubType(4); peace:SetDuration(10); peace:SetLocked(true)
	put(g, two, 2, 0, "proposed")
	two.UI.RequestAction("end"); frames(g, 10); assert(g.over == true); g.close(2)
	g.turn = (g.turn or 7) + 1; assert(#g.deals == 0); g.open(0)
	assert(#g.deals == 2, "both seat 1 trade offer and seat 2 urgent peace offer reach the person")
	assert(g.deals[1]:find("^1>0 proposed ") and g.deals[2]:find("^2>0 proposed "), "peace bypasses global offer throttle")

	-- On the next turn, seat 1 is still inside SoloOfferTurns cooldown for trade offers,
	-- yet a peace offer from seat 1 still goes through immediately (and ahead of a trade offer).
	g.sessions = {}; g.close(0); g.deals = {}; g.turn = 9; g.toFirst(); g.frame(0.01)
	offers(g, 0)
	local side1 = g.agent.DealManager.GetWorkingDeal("out", 1, 0)
	local peace1 = side1:AddItemOfType("agreement", 1)
	peace1:SetSubType(4); peace1:SetDuration(10); peace1:SetLocked(true)
	put(g, g.agent, 1, 0, "proposed")
	theirs(g)
	assert(#g.deals == 1 and g.deals[1]:find("^1>0 proposed ") and g.deals[1]:find("1x0", 1, true),
		"peace bypasses per-rival SoloOfferTurns cooldown and takes priority over ordinary trades")

	-- Delegations to the person respect global/per-rival offer pacing (no multi-rival popup storm).
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); two = g.other(2)
	g.agent.DiplomacyManager.RequestSession(1, 0, "DIPLOMATIC_DELEGATION")
	second(g)
	two.DiplomacyManager.RequestSession(2, 0, "RESIDENT_EMBASSY")
	two.UI.RequestAction("end"); frames(g, 10); assert(g.over == true); g.close(2)
	g.turn = (g.turn or 7) + 1; assert(#g.talks == 0); g.open(0)
	assert(#g.talks == 1 and g.talks[1] == "1>0 DIPLOMATIC_DELEGATION", "at most one delegation/offer popup per turn")
	-- Seat 1 is in SoloOfferTurns cooldown on turn 9.
	g.sessions = {}; g.close(0); g.talks = {}; g.turn = 9; g.toFirst(); g.frame(0.01)
	g.agent.DiplomacyManager.RequestSession(1, 0, "RESIDENT_EMBASSY")
	theirs(g)
	assert(#g.talks == 0, "human delegation/embassy obeys SoloOfferTurns cooldown")
end

-- The player can open diplomacy after the rival has left. Neither a
-- one-sided offer nor its working copy should be waiting for them.
do
	for _, kind in ipairs({"gold", "favor", "resource", "aid", "gpt"}) do
		g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
		local side = g.agent.DealManager.GetWorkingDeal("out", 1, 0)
		if kind == "aid" or kind == "gpt" then
			g.emergencies = {{EmergencyType="EMERGENCY_SEND_AID", TargetID=0, MemberIDs={1}, TurnsLeft=2}}
		end
		local item = side:AddItemOfType(g.emergencies and "gold" or kind, 1)
		item:SetAmount(30); item:SetDuration(kind == "gpt" and 30 or 0)
		g.agent.DealManager.SendWorkingDeal("proposed", 1, 0)
		assert(#g.table(1, 0) == 0, "no stale draft")
		theirs(g)
		assert(#g.deals == (kind == "aid" and 1 or 0), kind)
	end
end
-- The controller can open a negotiation, then abandon it before SendWorkingDeal.
-- Only that rival's unsent draft is ours to discard.
do
	local function abandon(mode)
		local h = game(0, person); fire(h.hooks.loaded); h.toFirst(); h.frame(.01)
		local a = h.agent
		local function offer(from, to, amount)
			local side = a.DealManager.GetWorkingDeal("out", from, to)
			local item = side:AddItemOfType("gold", from); item:SetAmount(amount)
			return item
		end
		local draft = offer(1, 0, 30)
		offer(0, 1, 5); offer(1, 2, 20)
		a.CivvisTrade = {sessions = {[0] = {}}, close = function(_, other) a.CivvisTrade.sessions[other] = nil end}
		a.CivvisOnDiplomacyStatement = function(_, _, statement)
			if mode == "cancel" then a.DealManager.SendWorkingDeal("closed", 1, 0); return end
			if mode == "pending" then h.pending = "1>0" end
			if mode == "incoming" then h.pending = "0>1" end
			if mode == "changed" then draft:SetAmount(60) end
			if mode == "session" then h.sessions["0>1"] = 98 end
			if mode == "unknown" then h.shared.DealManager.HasPendingDeal = function() return nil end end
			if mode ~= "timeout" and mode ~= "deactivated" and mode ~= "lost" then
				a.DiplomacyManager.CloseSession(statement.SessionID)
			end
		end
		a.DiplomacyManager.RequestSession(1, 0, "MAKE_DEAL")
		if mode == "timeout" then
			for _ = 1, 100 do a.CivvisSolo.answer() end
		elseif mode == "deactivated" then
			h.close(1)
		elseif mode == "lost" then
			h.X.CivvisSoloRelease()
			fire(h.hooks.peek)
		end
		assert(#h.table(0, 1) == 1 and #h.table(1, 2) == 1 and #h.deals == 0)
		return #h.table(1, 0)
	end
	for _, mode in ipairs({"close", "cancel", "timeout", "deactivated", "lost"}) do
		assert(abandon(mode) == 0, "unsent gift left after " .. mode)
	end
	for _, mode in ipairs({"pending", "incoming", "changed", "session", "unknown"}) do
		assert(abandon(mode) == 1, "unrelated draft removed during " .. mode)
	end
end
-- A zero amount in the person's column is not a reciprocal payment.
do
	for _, kind in ipairs({"gold", "favor", "resource"}) do
		local h = game(0, person); fire(h.hooks.loaded); h.toFirst(); h.frame(.01)
		local side = h.agent.DealManager.GetWorkingDeal("out", 1, 0)
		side:AddItemOfType("gold", 1):SetAmount(30)
		side:AddItemOfType(kind, 0):SetAmount(0)
		h.agent.DealManager.SendWorkingDeal("proposed", 1, 0)
		assert(#h.table(1, 0) == 0)
		theirs(h)
		assert(#h.deals == 0, "zero " .. kind .. " returned for a gift")
		assert(h.agent.CivvisSolo.humanOffer(0, {{kind="gold",from=1,amount=30},{kind=kind,from=0,amount=1}}))
	end
	local h = game(0, person)
	assert(h.agent.CivvisSolo.humanOffer(0, {{kind="gold",from=1,amount=30},{kind="agreement",from=0,amount=0}}))
end
-- Inter-AI Aid Request lump-Gold gifts cross CivvisSoloMail only during an active
-- Aid Emergency targeting the recipient where the sender is a member; ordinary
-- pure-Gold opinion gifts remain dropped.
do
	g = game(0, person); fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	local function sendGold(amount, duration)
		g.agent.DealManager.ClearWorkingDeal("out", 1, 2)
		local deal = g.agent.DealManager.GetWorkingDeal("out", 1, 2)
		local gold = deal:AddItemOfType("gold", 1)
		gold:SetDuration(duration or 0); gold:SetAmount(amount)
		g.agent.DealManager.SendWorkingDeal("proposed", 1, 2)
	end
	sendGold(120, 0)
	assert(g.X.CivvisSoloMail["1:2"] == nil, "ordinary Gold gift between engines is dropped")
	g.emergencies = { { EmergencyType = "EMERGENCY_SEND_AID", TargetID = 2, HasBegun = true, TurnsLeft = 5, MemberIDs = { 3 } } }
	sendGold(120, 0)
	assert(g.X.CivvisSoloMail["1:2"] == nil, "non-member Gold gift is still dropped")
	g.emergencies = { { EmergencyType = "EMERGENCY_SEND_AID", TargetID = 2, HasBegun = true, TurnsLeft = 5, MemberIDs = { 1, 3 } } }
	sendGold(120, 30)
	assert(g.X.CivvisSoloMail["1:2"] == nil, "GPT gift is not an Aid Request lump-Gold gift")
	sendGold(120, 0)
	assert(g.X.CivvisSoloMail["1:2"] ~= nil and g.X.CivvisSoloMail["1:2"].items[1].amount == 120, "active Aid Request Gold gift enters mail")
end

-- Human-facing Alliance proposals deliver locked ALLIANCE deals via CivvisSoloSpeak,
-- enforce escalating 15/30-turn refusal backoff via CivvisSolo.allyReady, and reset
-- once the alliance is enacted.
do
	g = game(0, person); fire(g.hooks.loaded); g.turn = 80; g.toFirst(); g.frame(0.01)
	assert(g.agent.CivvisSolo.allyReady(0) == true, "initial alliance ask ready")
	local side = g.agent.DealManager.GetWorkingDeal("out", 1, 0)
	local ally = side:AddItemOfType("agreement", 1)
	ally:SetSubType(6); ally:SetValueType(101); ally:SetDuration(30); ally:SetLocked(true)
	put(g, g.agent, 1, 0, "proposed")
	assert(g.agent.CivvisSolo.allyReady(0) == false, "same-turn duplicate alliance ask held")
	theirs(g)
	assert(#g.deals == 1 and g.deals[1]:find("^1>0 proposed "), "locked alliance proposal sent to human")
	assert(g.X.CivvisSoloAllied and g.X.CivvisSoloAllied[1].times == 1 and g.X.CivvisSoloAllied[1].turn == 81,
		"first human alliance offer recorded for backoff")
	-- Still inside 15-turn backoff on turn 95; clear on turn 96.
	g.sessions = {}; g.close(0); g.deals = {}; g.turn = 95; g.toFirst(); g.frame(0.01)
	assert(g.agent.CivvisSolo.allyReady(0) == false, "15-turn backoff active after first refusal")
	g.close(1); g.turn = 96; g.toFirst(); g.frame(0.01)
	assert(g.agent.CivvisSolo.allyReady(0) == true, "15-turn backoff expired")
	-- Second offer bumps backoff to 30 turns; enacting an alliance clears it on activation.
	local side2 = g.agent.DealManager.GetWorkingDeal("out", 1, 0)
	local ally2 = side2:AddItemOfType("agreement", 1)
	ally2:SetSubType(6); ally2:SetValueType(101); ally2:SetDuration(30); ally2:SetLocked(true)
	put(g, g.agent, 1, 0, "proposed")
	theirs(g)
	assert(g.X.CivvisSoloAllied[1].times == 2, "second human alliance offer escalates backoff")
	g.sessions = {}; g.close(0); g.turn = 115; g.toFirst(); g.frame(0.01)
	assert(g.agent.CivvisSolo.allyReady(0) == false, "30-turn backoff active after second refusal")
	-- Human accepts the alliance: next PlayerTurnActivated clears prior backoff.
	g.close(1); g.allied = { ["1+0"] = 0 }; g.turn = 116; g.toFirst(); g.frame(0.01)
	assert(g.X.CivvisSoloAllied[1] == nil, "enacted alliance clears refusal backoff")
end

-- Alliance refusal backoff persists across .Civ6Save reloads on the game thread
-- (CivvisSoloAllied1_<seat>) without UI-thread SetProperty writes, clears once
-- an alliance is enacted, and governed() tolerates missing modded Governor rows.
do
	local save = {}
	local function loadAllianceTurn(turn, activeAlliances)
		g = game(0, person)
		g.turn = turn
		g.allied = activeAlliances or {}
		for id, player in pairs(g.shared.Players) do
			function player:GetProperty(key) return stored(save[id .. "/" .. key]) end
			function player:SetProperty(key, value)
				assert(g.core, "no game writes on the UI thread")
				save[id .. "/" .. key] = value
			end
		end
		fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	end
	loadAllianceTurn(80)
	local side = g.agent.DealManager.GetWorkingDeal("out", 1, 0)
	local ally = side:AddItemOfType("agreement", 1)
	ally:SetSubType(6); ally:SetValueType(101); ally:SetDuration(30); ally:SetLocked(true)
	put(g, g.agent, 1, 0, "proposed")
	theirs(g)
	assert(save["0/CivvisSoloAllied1_1"] == "81|1", "alliance proposal persisted on game thread: " .. tostring(save["0/CivvisSoloAllied1_1"]))
	-- Reload at turn 90: 15-turn backoff survives reload and blocks immediate re-spam.
	loadAllianceTurn(90)
	assert(g.X.CivvisSoloAllied and g.X.CivvisSoloAllied[1] and g.X.CivvisSoloAllied[1].turn == 81 and g.X.CivvisSoloAllied[1].times == 1,
		"reloaded save restores CivvisSoloAllied backoff")
	assert(g.agent.CivvisSolo.allyReady(0) == false, "reloaded save enforces 15-turn alliance backoff")
	-- Reload at turn 96: backoff expires, second ask bumps persisted times to 2.
	loadAllianceTurn(96)
	assert(g.agent.CivvisSolo.allyReady(0) == true, "alliance backoff expires at turn 96 after reload")
	local side2 = g.agent.DealManager.GetWorkingDeal("out", 1, 0)
	local ally2 = side2:AddItemOfType("agreement", 1)
	ally2:SetSubType(6); ally2:SetValueType(101); ally2:SetDuration(30); ally2:SetLocked(true)
	put(g, g.agent, 1, 0, "proposed")
	theirs(g)
	assert(save["0/CivvisSoloAllied1_1"] == "97|2", "second alliance proposal persists times=2: " .. tostring(save["0/CivvisSoloAllied1_1"]))
	-- Enacted alliance clears the saved property on the rival's turn and stays clear on reload after expiry.
	loadAllianceTurn(98, { ["1+0"] = 0 })
	assert(g.X.CivvisSoloAllied[1] == nil, "active alliance suppresses restored backoff")
	assert(save["0/CivvisSoloAllied1_1"] == "", "active alliance clears persisted CivvisSoloAllied1_1 on game thread")
	loadAllianceTurn(128, {})
	assert(g.X.CivvisSoloAllied[1] == nil and g.agent.CivvisSolo.allyReady(0) == true,
		"expired alliance starts fresh after reload")
end

-- Peace deals carrying DealItemTypes.CITIES (demand or cede occupied town) use
-- Civ VI's 5-arg AddItemOfType(CITIES, from, receiver, sub, value) without calling
-- SetDuration, both to the human player and between fellow CIVVIS rivals.
-- With `cargo` the city has a resource, and Civ VI adds that to the deal by itself.
for _, cargo in ipairs({ false, true }) do
	g = game(0, person); g.cargo = cargo; fire(g.hooks.loaded); g.toFirst(); g.frame(0.01)
	local side = g.agent.DealManager.GetWorkingDeal("out", 1, 0)
	local peace = side:AddItemOfType("agreement", 1)
	peace:SetSubType(4); peace:SetDuration(10); peace:SetLocked(true)
	local city = side:AddItemOfType("city", 0, 1, 0, 65536)
	city:SetSubType(0); city:SetValueType(65536)
	put(g, g.agent, 1, 0, "proposed")
	theirs(g)
	assert(#g.deals == 1 and g.deals[1]:find("^1>0 proposed "), "city peace offer laid and sent to human")
	local laid = g.table(1, 0)
	assert(#laid == (cargo and 3 or 2) and laid[2].kind == "city" and laid[2].from == 0 and laid[2].to == 1
		and laid[2].sub == 0 and laid[2].value == 65536, "5-arg city item preserved to human")

	-- Between two CIVVIS rivals: CEDE_OCCUPIED (SubType 1) survives mail and lay() on ACCEPTED.
	g = game(0, person); g.cargo = cargo; fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); local two = g.other(2)
	for _, seat in ipairs({ 1, 2 }) do
		local agent = seat == 1 and g.agent or two
		local s = agent.DealManager.GetWorkingDeal("out", seat, 3 - seat)
		for _, from in ipairs({ 1, 2 }) do
			local p = s:AddItemOfType("agreement", from)
			p:SetSubType(4); p:SetDuration(10); p:SetLocked(true)
		end
		local c = s:AddItemOfType("city", 1, 2, 1, 131072)
		c:SetSubType(1); c:SetValueType(131072)
		put(g, agent, seat, 3 - seat, seat == 1 and "proposed" or "accepted")
		if seat == 1 then second(g) end
	end
	frames(g, 12)
	assert(#g.deals == 1 and g.deals[1]:find("^2>1 accepted "), "city peace offer enacted between CIVVIS rivals")
	local laid2 = g.table(2, 1)
	assert(#laid2 == (cargo and 4 or 3) and laid2[3].kind == "city" and laid2[3].from == 1 and laid2[3].to == 2
		and laid2[3].sub == 1 and laid2[3].value == 131072, "5-arg CEDE_OCCUPIED item preserved between rivals")
end

-- Active unit movement, combat playback and multi-frame board reads refresh
-- CivvisSoloMark's 45 s watchdog up to the per-turn ceiling, while another
-- rival's stray movement event or a stalled post-combat pause still times out.
for _, embedded in ipairs({ true, false }) do
	local set = embedded and { embedded = true, lineup = "site", changes = true, quiet = true, response = "7\t0\t0\n" }
		or { app = true, age = 1, lineup = "mixed", changes = true, quiet = true }
	local h = game(0, set)
	h.now = 100
	fire(h.hooks.loaded); h.toFirst()
	local open = h.X.CivvisSoloOpen
	h.frame(0.05)
	assert(open and not open.close)
	local function passSeconds(seconds)
		for _ = 1, seconds do
			h.now = h.now + 1
			h.frame(1.0)
		end
	end
	-- 80 s of own-seat moves, combats and suspended map slices (> 45 s SoloTurnSeconds).
	for step = 1, 8 do
		passSeconds(10)
		if step % 3 == 1 then
			fire(h.hooks.moved, 1, 12, 10 + step, 20, true)
			fire(h.hooks.move, 1, 12, 10 + step, 20)
			h.frame(0.05)
		elseif step % 3 == 2 then
			fire(h.hooks.attack, { [1] = { playerID = 1 } })
			h.frame(0.5)
			fire(h.hooks.done)
			h.frame(0.05)
		else
			open.reading = true
			local sliceHook = function() if open.polling then open.readSlice = 50 end end
			h.hooks.peek[#h.hooks.peek + 1] = sliceHook
			h.frame(0.5)
			h.hooks.peek[#h.hooks.peek] = nil
			open.reading = nil
		end
		assert(not open.close, "active wartime playback timed out at step " .. step)
		if embedded then assert(not h.scheduler.rests(1)) end
	end
	-- A move from seat 2 must NOT refresh seat 1's watchdog; 46 s of silence times out.
	passSeconds(25)
	fire(h.hooks.moved, 2, 99, 5, 5, true)
	fire(h.hooks.move, 2, 99, 5, 5)
	h.frame(0.5)
	assert(not open.close)
	passSeconds(21)
	assert(open.close == "timeout" or (embedded and open.close == "planner"),
		"stalled seat failed to time out after 46 s of silence: " .. tostring(open.close))
	if embedded then assert(h.scheduler.rests(1)) end
end

-- "Opponent animations: skip": Civ VI's two quick settings are on while anybody plays whom the
-- person is at peace with, and as the person set them at every other moment.
do
	local function quick(option, own, locked)
		local h = game(0, { embedded = true, lineup = "site", animations = option })
		local now, writes = { QuickMovement = own.QuickMovement == 1, QuickCombat = own.QuickCombat == 1 }, 0
		h.shared.Options = { GetUserOption = function(group, name) assert(group == "Gameplay"); return own[name] end }
		h.shared.UserConfiguration = {
			IsQuickMovement = function() return now.QuickMovement end, IsQuickCombat = function() return now.QuickCombat end,
			IsValueLocked = function(name) return locked == name end,
			SetValue = function(name, value)
				assert(now[name] ~= nil and (value == 0 or value == 1), "Options.lua writes a number")
				writes = writes + 1; now[name] = value == 1
			end }
		fire(h.hooks.loaded)
		local function is(movement, combat, when)
			assert(now.QuickMovement == movement and now.QuickCombat == combat, when)
		end
		return h, is, function() return writes end
	end
	local shown = { QuickMovement = 0, QuickCombat = 0 }
	do local option = "skip"
		local h, is, writes = quick(option, shown)
		h.open(0); is(false, false, "the person's own turn")
		h.close(0); h.open(1); is(true, true, "a rival at peace")
		local before = writes()
		h.close(1); h.open(2); is(true, true, "the next one"); assert(writes() == before, "nothing is written twice")
		h.war = "0>63"; h.close(2); fire(h.hooks.activated, 63); is(false, false, "barbarians are seen")
		h.war = nil; h.open(3); is(true, true, "and the rest not")
		-- It attacks the person in the middle of its turn.
		h.war = "0>3"; fire(h.hooks.warred, 3, 0); is(false, false, "an attack on the person is seen")
		h.close(3); h.war = nil; h.open(4); is(true, true, "at peace")
		h.close(4); h.open(0); is(false, false, "the person's turn again")
	end
	-- What the person chose themselves stays, also when they choose it while rivals play.
	local own = { QuickMovement = 1, QuickCombat = 0 }
	local h, is = quick("skip", own)
	h.toFirst(); is(true, true, "both for a rival")
	own.QuickMovement, own.QuickCombat = 0, 1
	h.close(1); h.open(0); is(false, true, "the new choice in the person's turn")
	h.war = "0>1"; h.close(0); h.open(1); is(false, true, "and against an enemy")
	-- Leaving the game in the middle of a rival's turn.
	h, is = quick("skip", shown); h.toFirst(); is(true, true, "a rival's turn"); h.shutdown(); is(false, false, "left the game")
	-- One that the game has locked is not touched, nor is an option that cannot be read.
	h, is = quick("skip", shown, "QuickCombat"); h.toFirst(); is(true, false, "a locked setting")
	h, is = quick("skip", { QuickMovement = 0 }); h.toFirst(); is(true, false, "an unreadable option")
	-- Off, as every game is that did not ask for it: nothing is ever written.
	for _, option in ipairs({ "normal", "", "nil" }) do
		local writes
		if option == "nil" then option = nil end
		h, is, writes = quick(option, shown); h.toFirst(); h.close(1); h.open(2); is(false, false, "off")
		h.shutdown(); assert(writes() == 0, "off never touches the settings")
	end
end

-- "Opponent animations: fast": Civ VI's clock runs three times as fast while a march or a
-- battle of somebody at peace with the person plays, and at no other moment.
do
	-- `power`: what the command does. `wall` is SQLite's clock, `ui` Civ VI's.
	local function fast(power, option)
		local h = game(0, { embedded = true, lineup = "site", animations = option or "fast", changes = true })
		h.wall, h.ui, h.scale, h.given = 1000, 50, 1, 0
		h.shared.Options = { GetUserOption = function() return 0 end }
		h.shared.UserConfiguration = { SetValue = function() error("fast leaves the options alone") end,
			IsQuickMovement = function() return false end, IsQuickCombat = function() return false end }
		h.shared.AutoProfiler = { RunCommand = function(text)
			if h.refuse_scale then error("no console") end
			h.given = h.given + 1
			h.scale = math.max(1, tonumber(text:match("^timescale (%d)$")) * power)
		end }
		h.shared.UI.GetElapsedTime = function() return h.ui end
		h.shared.DB = { Query = function(text) assert(text:find("julianday", 1, true)); return { { seconds = h.wall } } end }
		-- Real seconds of drawing at 50 draws a second.
		function h.pass(t) for _ = 1, t * 50 do h.wall, h.ui = h.wall + .02, h.ui + .02 * h.scale; h.frame(.02 * h.scale) end end
		fire(h.hooks.loaded)
		return h
	end
	local function real(h) local r = h.X.CivvisSoloRate; return h.ui / r.scale + r.offset end
	local h = fast(1)
	h.open(0); fire(h.hooks.moved, 0, 9, 1, 1); assert(h.scale == 1, "the person's own march")
	h.close(0); h.open(1); h.pass(.1); assert(h.scale == 1, "nothing plays")
	local began, from = real(h), h.wall
	fire(h.hooks.moved, 1, 42, 8, 5); assert(h.scale == 3 and h.X.CivvisTimeScale == 3, "a march")
	-- The planner hears how long a draw was by Civ VI's clock and divides. Our waits are real.
	local told, advance = {}, h.scheduler.advance
	h.scheduler.advance = function(open, dt, ...) told[#told + 1] = dt; return advance(open, dt, ...) end
	h.processing = true; h.pass(.02); h.processing = false; h.scheduler.advance = advance
	assert(#told == 1 and math.abs(told[1] - .06) < 1e-9 and math.abs(h.X.CivvisSoloOpen.work - .02) < 1e-9, "whose seconds")
	h.pass(.4); assert(h.scale == 3)
	fire(h.hooks.playback); assert(h.scale == 1 and h.X.CivvisTimeScale == 1, "its end")
	fire(h.hooks.attack, { { playerID = 1 }, { playerID = 2 }, x = 6, y = 5 }); assert(h.scale == 3, "a battle")
	h.pass(.4); fire(h.hooks.done); assert(h.scale == 1, "its end")
	h.pass(.2)
	assert(math.abs((real(h) - began) - (h.wall - from)) < 1e-6, "the agents' clock keeps real time")
	h.shared.CivvisClock = { raw = function() return h.ui end, now = function() return -1 end }
	h.other(2)
	local rate = h.X.CivvisSoloRate
	assert(math.abs(h.shared.CivvisClock.now() - real(h)) < 1e-9 and rate.offset ~= 0, "each agent reads that clock")
	h.X.CivvisSoloRate = nil; assert(h.shared.CivvisClock.now() == -1, "and its own without one"); h.X.CivvisSoloRate = rate
	-- An end that never comes.
	fire(h.hooks.attack, { { playerID = 1 }, { playerID = 2 }, x = 6, y = 5 }); h.pass(4.5); assert(h.scale == 3)
	h.pass(1); assert(h.scale == 1, "a battle without an end")
	fire(h.hooks.moved, 1, 42, 8, 5); assert(h.scale == 3); h.close(1); h.open(2); assert(h.scale == 1, "the next one's turn")
	-- At war, and a war that begins while a march plays.
	h.war = "0>2"; fire(h.hooks.moved, 2, 42, 8, 5); assert(h.scale == 1, "an enemy's march")
	h.close(2); h.open(3); fire(h.hooks.moved, 3, 42, 8, 5); assert(h.scale == 3)
	h.war = "0>3"; fire(h.hooks.warred, 3, 0); assert(h.scale == 1, "an attack on the person")
	h.war = nil
	-- The pause menu, and the person's own hand on the map.
	h.close(3); h.open(4); fire(h.hooks.moved, 4, 42, 8, 5); assert(h.scale == 3)
	h.menu = { IsHidden = function() return false end }; h.pass(.04); assert(h.scale == 1, "the menu is open")
	h.menu = nil; h.pass(.04); assert(h.scale == 3)
	h.shutdown(); assert(h.scale == 1 and h.X.CivvisTimeScale == nil and h.X.CivvisSoloRate == nil, "left the game")
	h = fast(1); h.toFirst(); fire(h.hooks.moved, 1, 42, 8, 5); assert(h.scale == 3)
	h.close(1); h.open(0); assert(h.scale == 1, "the person's turn")
	-- A Civ VI that takes the command and does nothing: a second of it, then never again.
	h = fast(0); h.toFirst()
	for _ = 1, 4 do fire(h.hooks.moved, 1, 42, 8, 5); h.pass(.4); fire(h.hooks.playback) end
	assert(h.given == 6, "given again: " .. h.given)
	-- One that refuses it.
	h = fast(1); h.refuse_scale = true; h.toFirst(); fire(h.hooks.moved, 1, 42, 8, 5)
	h.refuse_scale = nil; h.pass(.1); assert(h.given == 0 and h.X.CivvisTimeScale ~= 3, "asked once")
	-- And without the option there is no command and no clock.
	h = fast(1, "normal"); h.toFirst(); fire(h.hooks.moved, 1, 42, 8, 5); h.pass(.1)
	assert(h.given == 0 and h.X.CivvisSoloRate == nil and h.X.CivvisTimeScale == nil, "off")
end

-- Civ VI chooses the Dedications of a new era as a rival's turn starts, and asks which ones
-- the seat wants or does not (CivvisSolo.sql).
do
	local h = game(0, {embedded=true, lineup="site"})
	fire(h.hooks.loaded)
	local X, wants, saved = h.X, h.hooks.wants[1], {}
	h.shared.GameInfo.Types = function()
		local at, rows = 0, {"COMMEMORATION_RELIGIOUS", "UNIT_SCOUT", "COMMEMORATION_CULTURAL", "COMMEMORATION_INFRASTRUCTURE"}
		return function() at = at + 1; return rows[at] and { Type = rows[at] } end
	end
	for id = 0, 2 do
		local player = h.shared.Players[id]
		function player:GetProperty(key) return saved[id .. key] end
		function player:SetProperty(key, value) saved[id .. key] = value end
	end
	assert(not wants(1, 1) and not wants(1, 101), "no word yet: Civ VI's own choice")
	h.era = 2
	h.agent.CivvisK = { dedicationWish = function(id) assert(id == 1); return h.era .. ":,COMMEMORATION_INFRASTRUCTURE," end }
	fire(h.hooks.era)
	local function asked()
		assert(wants(1, 2) and not wants(1, 102), "INFRASTRUCTURE is the second by name")
		for _, other in ipairs({1, 3}) do assert(not wants(1, other) and wants(1, other + 100)) end
	end
	asked()
	assert(not wants(0, 2) and not wants(0, 101), "the person chooses for themselves")
	assert(not wants(1, 4) and not wants(1, 104), "one that the rules lack")
	-- Civ VI holds on to a yes for twenty turns, so what it was told stands until the next era.
	X.CivvisSoloWishes[1] = "2:,COMMEMORATION_RELIGIOUS,COMMEMORATION_CULTURAL,"
	asked()
	X.CivvisSoloWishes = nil
	asked()
	-- A plan that is ready when Civ VI asks knows better than the agent. It lasts in a save.
	h.era = 3
	fire(h.hooks.era)
	X.CivvisSoloWishes[1] = "3:,COMMEMORATION_RELIGIOUS,COMMEMORATION_CULTURAL,"
	for _ = 1, 2 do
		assert(wants(1, 1) and wants(1, 3) and wants(1, 102) and not wants(1, 2) and not wants(1, 101))
		X.CivvisSoloWishes = nil
	end
end

print(packageRoot and "solo_seat_test: packaged handoffs ok" or "solo_seat_test: ok")
