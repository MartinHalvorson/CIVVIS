-- ⚠ lupa's Lua 5.1.5 (the local runner) barriers the CLOSURE in
-- lua_setupvalue, not the shared UpVal, so a value written into an upvalue the
-- collector has already marked can be freed while still referenced: the merge
-- 7bd809bdb crashed order_queue_test 6/6 (SIGSEGV/BUS/ABRT/TRAP, varying) right
-- after its agent reload, and heap layout decided which tree crashed (-4f
-- root-caused it, 2026-10-05). A full collection first leaves nothing marked.
-- Harmless under the real lua5.1 CI runs.
do
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end

-- The per-unit order queue: a unit's later orders wait for its earlier ones.
--
-- ⚠ Loads the SHIPPED `CivvisControlAgent.lua` and drives its own
-- `applyOrders` / `CivvisQueue` against a fake host, so the sequencing the
-- live seat relies on is the sequencing the agent performs — not a
-- re-implementation that would pass while the agent kept the old
-- one-order-per-unit behaviour.
--
-- What is checked:
--   1. the FIRST order per unit is issued at once, every later one is queued;
--   2. a queued strike waits until the walk before it has arrived, then fires;
--   3. a unit whose first order was refused gets no follow-up (named);
--   4. a queued unit the host reports gone is refused by name, not dereferenced;
--   5. a settler's refused FOUND_CITY is retried behind its walk;
--   6. the turn is held while a queue is pending and released when it drains;
--   7. the stall cap gives up by name;
--   8. every unmentioned combat unit is given a holding order, regardless of
--      location. A held unit with no order at all blocks the end of the turn;
--   8b. an unmentioned civilian is told to skip for the same reason:
--      exclusion is not a disposition.
--   9. an asynchronous Governor assignment is submitted once per turn, not
--      once per replan frame, while still retrying on the next turn.
--   10. a MOVE_TO -> FORTIFY handoff gets one settlement pass so an accepted
--      host operation cannot be cancelled before fortification lands.
--
-- Run: lua5.1 tools/civ6_control/mod/order_queue_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = {
	CivvisApplyOrders = true, CivvisQueue = true, CivvisResolveActions = true,
	CivvisApplyOrder = true,
}
-- Real tables the agent indexes with real keys.
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
ActivityTypes = { ACTIVITY_OPERATION = "operation" }
UnitCommandTypes = {}
Map = {
	GetPlotDistance = function(x1, y1, x2, y2)
		-- Manhattan-ish is enough for a radius test on an offset grid.
		return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
	end,
	GetPlot = function() return nil end,
}
GameInfo = setmetatable({}, { __index = function(_, k)
	if k == "UnitOperations" or k == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	if k == "Units" then
		return setmetatable({}, { __index = function(_, name)
			if name == "UNIT_SETTLER" then return { UnitType = name, Combat = 0, RangedCombat = 0 } end
			if name == "UNIT_ARCHER" then return { UnitType = name, Combat = 15, RangedCombat = 25 } end
			return { UnitType = name, Combat = 20, RangedCombat = 0 }
		end })
	end
	return stub()
end })
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

-- ---------------------------------------------------------------- fake host
local host = { units = {}, ops = {}, commands = {}, allow_cancel = false,
	defer_cancel = false,
	refuse = {}, contacts = {}, governor_requests = {}, cities = {} }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end,
		GetX = function() return u.x end,
		GetY = function() return u.y end,
		GetMovesRemaining = function() return u.moves end,
		GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end,
		GetDamage = function() return u.damage or 0 end,
		GetReligionType = function() return u.faith end,
		GetReligiousHealCharges = function() return u.heals end,
		GetGreatPerson = function() return nil end,
		GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return u.formed or 1 end,
		GetAttacksRemaining = function() return u.attacks or 1 end,
		IsEmbarked = function() return u.embarked == true end,
		GetActivityType = function() return u.activity end,
	}
end
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[id]
		if u == nil or u.gone then return nil end
		return unitObject(u)
	end,
	GetActivityType = function(unit)
		return host.units[unit.GetID()].activity
	end,
	CanStartOperation = function(unit, hash, _, params)
		local id = unit.GetID()
		if host.refuse[id] and host.refuse[id][hash] then return false end
		return true
	end,
	RequestOperation = function(unit, hash, params)
		local u = host.units[unit.GetID()]
		host.ops[#host.ops + 1] = { id = u.id, op = hash,
			x = params and params.x or nil, y = params and params.y or nil }
		if hash == "UNITOPERATION_MOVE_TO" or hash == "UNITOPERATION_REBASE" then
			-- Asynchronous, like the host: the unit arrives only when the
			-- test says so (`host.arrive`), unless the walk was priced dead.
			u.pendingX, u.pendingY = params.x, params.y
			if u.active_operation then u.activity = "operation" end
		end
	end,
	CanStartCommand = function(_, hash)
		return hash == "UNITCOMMAND_CANCEL" and host.allow_cancel
	end,
	RequestCommand = function(unit, hash)
		host.commands[#host.commands + 1] = { id = unit.GetID(), command = hash }
		if hash == "UNITCOMMAND_CANCEL" and not host.defer_cancel then
			host.units[unit.GetID()].activity = nil
		end
	end,
}
PlayerOperations = {
	PARAM_GOVERNOR_TYPE = "governor_type",
	PARAM_PLAYER_ONE = "player_one",
	PARAM_CITY_DEST = "city_dest",
	ASSIGN_GOVERNOR = "assign_governor",
}
GameInfo.Governors = {
	GOVERNOR_THE_MERCHANT = {
		Hash = "GOVERNOR_THE_MERCHANT", Index = 17,
	},
}
CityManager = {
	GetCity = function(owner, id)
		return host.cities[id] and { owner = owner, id = id } or nil
	end,
}
UI = {
	RequestPlayerOperation = function(pid, operation, params)
		host.governor_requests[#host.governor_requests + 1] = {
			pid = pid, operation = operation, params = params,
		}
	end,
}
function host.arrive(id)
	local u = host.units[id]
	if u.pendingX ~= nil then
		u.x, u.y = u.pendingX, u.pendingY
		u.pendingX, u.pendingY = nil, nil
		u.moves = math.max(0, (u.moves or 0) - 1)
	end
end
function host.deactivate(id)
	host.units[id].activity = nil
end
local function members(list)
	return function()
		local i = 0
		return function()
			i = i + 1
			if list[i] == nil then return nil end
			return i, list[i]
		end
	end
end
local player = setmetatable({
	GetGovernors = function()
		return {
			HasGovernor = function(_, hash) return hash == "GOVERNOR_THE_MERCHANT" end,
			GetGovernor = function() return nil end,
		}
	end,
	GetUnits = function()
		local objs = {}
		for _, u in pairs(host.units) do
			if not u.gone then objs[#objs + 1] = unitObject(u) end
		end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function() return { Members = members({}) } end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	IsTurnActive = function() return true end,
}, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	-- One barbarian seat with the hostile units the test plants.
	return setmetatable({
		IsBarbarian = function() return true end,
		GetUnits = function()
			local objs = {}
			for _, u in ipairs(host.contacts) do objs[#objs + 1] = unitObject(u) end
			return { Members = members(objs) }
		end,
		GetCities = function() return { Members = members({}) } end,
	}, { __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end,
                  GetAliveMajorIDs = function() return { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function() return true end, IsRevealed = function() return true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return 7 end }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))

local applyOrders = rawget(_G, "CivvisApplyOrders")
local queue = rawget(_G, "CivvisQueue")
local resolveActions = rawget(_G, "CivvisResolveActions")
assert(type(applyOrders) == "function", "CivvisApplyOrders is not exported")
assert(type(queue) == "table", "CivvisQueue is not exported")
assert(type(resolveActions) == "function", "CivvisResolveActions is not exported")
resolveActions()

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function ops(id)
	local out = {}
	for _, o in ipairs(host.ops) do
		if id == nil or o.id == id then out[#out + 1] = o.op end
	end
	return table.concat(out, ",")
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end
	end
	return nil
end
local function field(line, name)
	if line == nil then return nil end
	local v = line:match('"' .. name .. '":(%-?%d+)')
	return v and tonumber(v) or line:match('"' .. name .. '":"([^"]*)"')
end
local function row(subject, verb, x, y)
	return { kind = "unit", subject = subject, verb = verb, x = x, y = y }
end
local function reset()
	host.units, host.ops, host.commands, host.refuse, host.contacts = {}, {}, {}, {}, {}
	host.governor_requests, host.cities = {}, {}
	host.allow_cancel, host.defer_cancel = false, false
	queue.reset(7)
end

-- Both current Single Player controllers enter through Hot Seat.
local function withSoloControllers(cfg, run)
	local members, solo = rawget(_G, "ExposedMembers"), rawget(_G, "CivvisSolo")
	-- The built-in planner gets the encoded receipts through its own channel.
	CivvisSolo = { channel = { emit = function(_, _, line) LOG[#LOG + 1] = line end } }
	local keys = {"Hotseat", "SoloSeat", "SoloNamed", "SoloEmbedded"}
	local saved = {}
	for _, key in ipairs(keys) do saved[key] = rawget(cfg, key) end
	rawset(cfg, "Hotseat", true)
	rawset(cfg, "SoloSeat", true)
	rawset(cfg, "SoloNamed", true)
	for _, embedded in ipairs({true, false}) do
		rawset(cfg, "SoloEmbedded", embedded)
		ExposedMembers = { CivvisSoloApp = not embedded and {} or nil }
		run(embedded and "built-in" or "app")
	end
	ExposedMembers, CivvisSolo = members, solo
	for _, key in ipairs(keys) do rawset(cfg, key, saved[key]) end
end

-- A named computer has a turn of its own in Single Player. Its configuration
-- says Hotseat, and its tag contains neither a test number nor the map.
local function withRivalTurn(cfg, run)
	local before, sent, tag = Game.GetLocalPlayer, UI.HasSentTurnComplete, cfg.RunTag
	Game.GetLocalPlayer = function() return PID end
	UI.HasSentTurnComplete = function() return false end
	withSoloControllers(cfg, function(mode)
		CivvisSolo.seat, CivvisSolo.person = PID, function() return 1 end
		CivvisSolo.open = function() return true end
		cfg.RunTag = mode .. "-p1"
		run(mode)
	end)
	Game.GetLocalPlayer, UI.HasSentTurnComplete, cfg.RunTag = before, sent, tag
end

-- single-20261225T165520Z-p2, turn 88 frame 0. The Pike's strike record
-- named (49,10) as the first of two steps to a city at 200/200 damage.
-- The Musketman occupied that step on its way to attack (48,9). The Pike
-- actually went to (50,12), then back to (49,11), leaving its attack unused.
do
	local config
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == "cfg" then config = value; break end
	end
	local before = {}
	for _, key in ipairs({"SoloSeat", "CivvisDecides", "OrderQueueGraceTicks", "Hotseat"}) do
		before[key] = rawget(config, key)
	end
	local oldSolo, oldUnits, oldWar = rawget(_G, "CivvisSolo"), GameInfo.Units, player.GetDiplomacy
	local oldLayer = rawget(_G, "Units")
	local oldPath, oldRequest = UnitManager.GetMoveToPathEx, UnitManager.RequestOperation
	local oldPlot, oldIndex, oldDist = Map.GetPlot, Map.GetPlotIndex, Map.GetPlotDistance
	local oldByIndex, oldEnd, oldVisibility = Map.GetPlotByIndex, UI.HasSentTurnComplete, rawget(PlayersVisibility, PID)
	local lead, pike, other = 14024775, 11534354, 13172806
	local mode, conflict
	local function index(x, y) return y * 100 + x end
	Map.GetPlotIndex = index
	Map.GetPlotByIndex = function(i)
		return { GetX = function() return i % 100 end, GetY = function() return math.floor(i / 100) end }
	end
	Map.GetPlotDistance = function(x, y, a, b)
		local dq = a - math.floor(b / 2) - x + math.floor(y / 2)
		return math.max(math.abs(dq), math.abs(b - y), math.abs(dq + b - y))
	end
	Map.GetPlot = function(x, y)
		return {
			IsCity = function() return x == 48 and y == 10 and mode ~= "field" end,
			GetOwner = function() return mode == "captured" and PID or 1 end,
		}
	end
	Units = { GetUnitsInPlotLayerID = function(x, y)
		if mode == "unreadable" then return nil end
		if mode == "occupied" then return {{ GetOwner = function() return PID end }} end
		return {}
	end }
	player.GetDiplomacy = function() return { IsAtWarWith = function(_, owner) return owner == 1 and mode ~= "peace" end } end
	CivvisSolo = { seat = PID, person = function() return mode == "human" and PID or 2 end, open = function() return true end }
	UI.HasSentTurnComplete = function() return mode == "closed" end
	PlayersVisibility[PID] = { IsVisible = function() return mode ~= "fog" end }
	GameInfo.Units = {}
	for _, kind in ipairs({"UNIT_MUSKETMAN", "UNIT_PIKE_AND_SHOT", "UNIT_COURSER"}) do
		GameInfo.Units[kind] = { UnitType = kind, Domain = "DOMAIN_LAND", Combat = 55, FormationClass = "FORMATION_CLASS_LAND_COMBAT" }
	end
	UnitManager.GetMoveToPathEx = function(unit, dest)
		local from = index(unit:GetX(), unit:GetY())
		if unit:GetID() == pike and dest == 1048 then
			if mode == "unknown" then return nil end
			return { plots = { mode == "stale" and 1148 or from, mode == "different" and 1148 or 1049, dest },
				turns = { 0, 1, mode == "later" and 2 or 1 } }
		end
		return { plots = { from, dest }, turns = { 0, 1 } }
	end
	UnitManager.RequestOperation = function(unit, hash, params)
		oldRequest(unit, hash, params)
		if unit:GetID() == pike and host.units[lead].y ~= 9 then
			conflict = true
			host.units[pike].pendingX, host.units[pike].pendingY = 50, 12
		end
	end
	local function begin(case)
		reset(); LOG = {}; mode, conflict = case, false
		rawset(config, "SoloSeat", case ~= "ordinary")
		rawset(config, "CivvisDecides", true)
		rawset(config, "OrderQueueGraceTicks", 5)
		rawset(config, "Hotseat", true) -- install.solo_seat_config enables both flags.
		host.units[lead] = { id = lead, kind = "UNIT_MUSKETMAN", x = 50, y = 11, moves = 3 }
		host.units[pike] = { id = pike, kind = "UNIT_PIKE_AND_SHOT", x = 49, y = 11, moves = 2 }
		host.units[other] = { id = other, kind = "UNIT_COURSER", x = 48, y = 11, moves = 5 }
		local rows = { row(lead, "MOVE_TO", 49, 10), row(lead, "ATTACK", 48, 9),
			row(pike, "ATTACK", 48, 10), row(other, "MOVE_TO", 48, 12) }
		if case == "stationary" then table.remove(rows, 2) end
		if case == "same_city" then rows[2].y = 10 end
		if case == "already_there" then host.units[lead].x, host.units[lead].y = 49, 10 end
		if case == "embarked" then host.units[lead].embarked = true end
		if case == "no_attack" then host.units[pike].attacks = 0 end
		if case == "refused" then host.refuse[lead] = { UNITOPERATION_MOVE_TO = true } end
		applyOrders(player, PID, 7, rows)
		host.arrive(other)
	end
	local function drain() queue.drain(player, PID, 7) end
	begin()
	check("city approach: no premature diversion to (50,12)", conflict, false)
	check("city approach: unrelated walk proceeds immediately", host.ops[2] and host.ops[2].id, other)
	check("city approach: identifies earlier mover", field(lastEvent("queue_city_approach_wait"), "ahead"), lead)
	drain()
	check("city approach: a still empty tile is reserved", ops(pike), "")
	host.arrive(lead); drain()
	check("city approach: peer attacks before the Pike", host.ops[3] and host.ops[3].id, lead)
	check("city approach: accepted peer attack is not vacancy", ops(pike), "")
	host.arrive(lead); drain(); drain()
	check("city approach: original attack sent once", ops(pike), "UNITOPERATION_MOVE_TO")
	check("city approach: correct target x", host.units[pike].pendingX, 48)
	check("city approach: correct target y", host.units[pike].pendingY, 10)
	check("city approach: no remaining orders", queue.pendingCount(), 0)
	check("city approach: both queued requests issued", field(lastEvent("orders_queue"), "strikes_landed"), 2)
	for _, case in ipairs({"stationary", "refused", "unknown", "stale", "different", "later", "field",
			"peace", "human", "closed", "ordinary", "fog", "same_city", "already_there", "embarked", "no_attack"}) do
		begin(case)
		check("city approach: no new wait for " .. case, queue.pending[pike], nil)
	end
	for _, case in ipairs({"stuck", "occupied", "unreadable", "peace", "fog", "human", "closed", "captured",
			"different", "illegal", "peer_refusal", "missing"}) do
		begin()
		if case == "peer_refusal" then host.refuse[lead] = { UNITOPERATION_MOVE_TO = true } end
		host.arrive(lead); drain()
		mode = case
		if case ~= "stuck" then host.arrive(lead) end
		if case == "missing" then host.units[lead].gone = true end
		if case == "illegal" then host.refuse[pike] = { UNITOPERATION_MOVE_TO = true } end
		for _ = 1, 5 do drain() end
		check("city approach: no request after " .. case, ops(pike), "")
		check("city approach: bounded after " .. case, queue.pendingCount(), 0)
		check("city approach: refusal counted after " .. case, field(lastEvent("orders_queue"), "refused"), case == "peer_refusal" and 2 or 1)
		check("city approach: no credit after " .. case, field(lastEvent("orders_queue"), "strikes_landed"), case == "peer_refusal" and 0 or 1)
	end
	-- India T52f0. The Knight stopped at (15,12), then attacked a Spearman
	-- on (15,11). At tick 6 Firaxis reported no_path for the wounded
	-- Man-at-Arms and dropped its second leg. The very next host_move was
	-- the Knight's advance. Both escort and ram were still on (14,12) T53.
	local knight, guard, ram = 1638417, 1245195, 1310732
	local oldTurn, oldLocal = Game.GetCurrentGameTurn, Game.GetLocalPlayer
	Game.GetCurrentGameTurn = function() return mode == "next_turn" and 53 or 52 end
	Game.GetLocalPlayer = function() return mode == "handoff" and 2 or PID end
	GameInfo.Units.UNIT_KNIGHT = GameInfo.Units.UNIT_COURSER
	GameInfo.Units.UNIT_MAN_AT_ARMS = GameInfo.Units.UNIT_MUSKETMAN
	GameInfo.Units.UNIT_BATTERING_RAM = { UnitType = "UNIT_BATTERING_RAM", FormationClass = "FORMATION_CLASS_SUPPORT" }
	GameInfo.Units.UNIT_SIEGE_TOWER = { UnitType = "UNIT_SIEGE_TOWER", FormationClass = "FORMATION_CLASS_SUPPORT" }
	local function escort(case)
		reset(); LOG = {}; mode = case
		config.SoloSeat = case ~= "ordinary"
		host.units[knight] = { id = knight, kind = "UNIT_KNIGHT", x = 13, y = 14, moves = 4, damage = 20 }
		host.units[guard] = { id = guard, kind = "UNIT_MAN_AT_ARMS", x = 14, y = 12, moves = 2, damage = 44, formed = 2 }
		host.units[ram] = { id = ram, kind = "UNIT_BATTERING_RAM", x = 14, y = 12, moves = 2, formed = 2 }
		host.units[other] = { id = other, kind = "UNIT_COURSER", x = 10, y = 10, moves = 4 }
		local rows = {row(knight,"MOVE_TO",15,12), row(knight,"ATTACK",15,11),
			row(guard,"MOVE_TO",15,12), row(guard,"MOVE_TO",15,13), row(other,"MOVE_TO",10,11)}
		if case == "refused" then host.refuse[knight] = { UNITOPERATION_MOVE_TO = true }
		elseif case == "no_attack" then host.units[knight].attacks = 0
		elseif case == "no_strike" then table.remove(rows, 2)
		elseif case == "distant" then rows[2].y = 10
		elseif case == "conflict" then rows[5].x, rows[5].y = 15, 12
		elseif case == "reserved_end" then rows[5].x, rows[5].y = 15, 13
		elseif case == "peer_tail" then rows[6] = row(knight,"FORTIFY")
		elseif case == "own_tail" then rows[6] = row(guard,"FORTIFY")
		elseif case == "unlinked" then host.units[guard].formed = 1
		elseif case == "spent_ram" then host.units[ram].moves = 0
		elseif case == "civilian" then host.units[ram].kind = "UNIT_SETTLER"
		elseif case == "tower" then host.units[ram].kind = "UNIT_SIEGE_TOWER"
		elseif case == "partner_busy" then rows[6] = row(ram,"MOVE_TO",14,13)
		elseif case == "healthy" then host.units[guard].damage = 0
		elseif case == "not_waypoint" then table.remove(rows, 4)
		elseif case == "switch" then rows[4].verb = "ATTACK" end
		applyOrders(player, PID, 52, rows)
	end
	local function tick() queue.drain(player, PID, 52) end
	local function arrive()
		host.arrive(guard)
		host.units[ram].x, host.units[ram].y = host.units[guard].x, host.units[guard].y
	end
	config.OrderQueueGraceTicks = 30
	escort()
	check("T52 escort waits on Knight before it arrives", ops(guard), "")
	check("T52 another soldier moves immediately", ops(other), "UNITOPERATION_MOVE_TO")
	host.arrive(other); tick()
	check("T52 opening vacancy is insufficient", ops(guard), "")
	host.arrive(knight); tick()
	check("T52 Knight attacks first", host.units[knight].pendingY, 11)
	for _ = 3, 6 do tick() end
	check("T52 accepting an attack does not prove vacancy", ops(guard), "")
	host.arrive(knight); tick()
	check("T52 original first step dispatched once", ops(guard), "UNITOPERATION_MOVE_TO")
	check("T52 first stop", host.units[guard].pendingY, 12)
	arrive(); tick()
	check("T52 second step follows arrival", host.units[guard].pendingY, 13)
	arrive(); tick()
	check("T52 two original requests only", ops(guard), "UNITOPERATION_MOVE_TO,UNITOPERATION_MOVE_TO")
	check("T52 no pending work", queue.pendingCount(), 0)
	check("T52 strike and two queued walks, no duplicate", field(lastEvent("orders_queue"), "applied"), 3)
	config.OrderQueueGraceTicks = 5
	escort("tower")
	check("T52 tower waits on the same crossing", field(lastEvent("queue_escort_approach_wait"), "ahead"), knight)
	for _, case in ipairs({"human", "closed", "ordinary", "handoff", "next_turn", "fog", "refused",
			"no_strike", "no_attack", "distant", "conflict", "reserved_end", "peer_tail", "own_tail",
			"unlinked", "civilian", "spent_ram", "partner_busy", "healthy", "not_waypoint", "switch"}) do
		escort(case)
		check("T52 no new delay for " .. case, queue.pending[guard] and queue.pending[guard].departure_wait, nil)
		check("T52 original request for " .. case, ops(guard), "UNITOPERATION_MOVE_TO")
	end
	for _, case in ipairs({"human", "handoff", "next_turn", "closed", "occupied", "fog", "unreadable",
			"blocked", "still", "wrong", "no_step", "death", "gone", "spent", "changed", "lost_ram", "refuse_strike", "refuse_step"}) do
		escort(); host.arrive(other)
		if case == "refuse_strike" then host.refuse[knight] = { UNITOPERATION_MOVE_TO = true } end
		if case ~= "no_step" then host.arrive(knight) end
		tick()
		mode = case
		if case ~= "still" and case ~= "no_step" then host.arrive(knight) end
		if case == "death" then host.units[knight].gone = true end
		if case == "gone" then host.units[guard].gone = true end
		if case == "lost_ram" then host.units[ram].gone = true end
		if case == "spent" then host.units[guard].moves = 0 end
		if case == "wrong" then host.units[knight].x = 16 end
		if case == "changed" then host.units[guard].y = 13 end
		if case == "refuse_step" then host.refuse[guard] = { UNITOPERATION_MOVE_TO = true } end
		local path = UnitManager.GetMoveToPathEx
		if case == "blocked" then UnitManager.GetMoveToPathEx = function() return nil end end
		for _ = 1, 7 do tick() end
		UnitManager.GetMoveToPathEx = path
		check("T52 no dispatch for " .. case, ops(guard), "")
		check("T52 no indefinite hold for " .. case, queue.pendingCount(), 0)
		local skipped = case == "refuse_strike" or case == "no_step"
		check("T52 no credit after " .. case, field(lastEvent("orders_queue"), "refused"), skipped and 3 or 2)
	end
	for _, case in ipairs({"handoff", "occupied", "next_turn", "unlinked", "unlanded"}) do
		escort(); host.arrive(other); host.arrive(knight); tick(); host.arrive(knight); tick()
		mode = case
		if case ~= "unlanded" then arrive() end
		if case == "unlinked" then host.units[guard].formed = 1 end
		for _ = 1, 7 do tick() end
		check("T52 no second leg after " .. case, ops(guard), "UNITOPERATION_MOVE_TO")
		check("T52 drains after " .. case, queue.pendingCount(), 0)
	end
	Game.GetCurrentGameTurn, Game.GetLocalPlayer = oldTurn, oldLocal
	for _, key in ipairs({"SoloSeat", "CivvisDecides", "OrderQueueGraceTicks", "Hotseat"}) do rawset(config, key, before[key]) end
	Units = oldLayer
	CivvisSolo, GameInfo.Units, player.GetDiplomacy = oldSolo, oldUnits, oldWar
	UnitManager.GetMoveToPathEx, UnitManager.RequestOperation = oldPath, oldRequest
	Map.GetPlot, Map.GetPlotIndex, Map.GetPlotDistance = oldPlot, oldIndex, oldDist
	Map.GetPlotByIndex, UI.HasSentTurnComplete, PlayersVisibility[PID] = oldByIndex, oldEnd, oldVisibility
	reset()
end

-- Private Solo Rome, T70 f0. A wounded Warrior swaps with the carrier
-- and a new Siege Tower walks onto the carrier's future tile. Firaxis
-- refused the link before either arrival. Both were there next turn.
do
	local cfg
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == "cfg" then cfg = value; break end
	end
	local keys, saved = {"SoloSeat", "CivvisDecides", "OrderQueueGraceTicks", "Hotseat"}, {}
	for _, key in ipairs(keys) do saved[key] = rawget(cfg, key) end
	local oldSolo, oldEnd = rawget(_G, "CivvisSolo"), UI.HasSentTurnComplete
	local oldCommand, params = UnitManager.CanStartCommand, UnitCommandTypes
	UnitCommandTypes = { PARAM_UNIT_PLAYER = "player", PARAM_UNIT_ID = "unit" }
	local carrier, hurt, tower, other = 131073, 589830, 2752521, 1966083
	local mode, asks
	CivvisSolo = { seat = PID, person = function() return mode == "human" and PID or 2 end,
		open = function() return mode ~= "handoff" end }
	UI.HasSentTurnComplete = function() return false end
	UnitManager.CanStartCommand = function(unit, hash, args)
		if hash ~= "UNITCOMMAND_ENTER_FORMATION" then return oldCommand(unit, hash) end
		asks = asks + 1
		local target = host.units[args.unit]
		return mode ~= "denied" and args.player == PID and args.unit == tower and unit:GetID() == carrier
			and unit:GetX() == target.x and unit:GetY() == target.y
	end
	local function start(case)
		reset()
		mode, asks, LOG = case, 0, {}
		rawset(cfg, "SoloSeat", case ~= "ordinary")
		rawset(cfg, "CivvisDecides", true)
		rawset(cfg, "Hotseat", true)
		rawset(cfg, "OrderQueueGraceTicks", 4)
		host.units[carrier] = { id = carrier, kind = "UNIT_WARRIOR", x = 16, y = 11, moves = 2 }
		host.units[hurt] = { id = hurt, kind = "UNIT_WARRIOR", x = 17, y = 10, moves = 2, damage = 56 }
		host.units[tower] = { id = tower, kind = "UNIT_SIEGE_TOWER", x = 15, y = 10, moves = 2 }
		host.units[other] = { id = other, kind = "UNIT_WARRIOR", x = 14, y = 11, moves = 2 }
		if case == "refused" then host.refuse[tower] = { UNITOPERATION_MOVE_TO = true } end
		if case == "swap_refused" then host.refuse[hurt] = { UNITOPERATION_SWAP_UNITS = true } end
		if case == "medic" then host.units[tower].kind = "UNIT_MEDIC" end
		if case == "ram" then host.units[tower].kind = "UNIT_BATTERING_RAM" end
		local orders = {
			row(tower, "MOVE_TO", 17, 10),
			row(carrier, "ENTER_FORMATION", PID, tower), row(other, "MOVE_TO", 13, 11),
			case == "denied" and row(carrier, "MOVE_TO", 16, 9) or nil,
		}
		if case == "stationary" then
			host.units[hurt].gone = true
			host.units[carrier].x, host.units[carrier].y = 17, 10
		else
			table.insert(orders, 1, row(hurt, "SWAP", 16, 11))
		end
		applyOrders(player, PID, 7, orders)
		host.arrive(other)
	end
	local function exchange()
		host.units[carrier].x, host.units[carrier].y = 17, 10
		host.units[hurt].x, host.units[hurt].y = 16, 11
	end
	local function tick() queue.drain(player, PID, 7) end
	for _, case in ipairs({"tower", "ram"}) do
		start(case)
		check("siege escort waits for the pair", asks, 0)
		check("tracks the ordered partner", field(lastEvent("queue_siege_link_wait"), "partner"), tower)
		check("unrelated walk runs immediately", ops(other), "UNITOPERATION_MOVE_TO")
		if case == "tower" then host.arrive(tower) else exchange() end
		tick()
		check("one arrival cannot release the link", asks, 0)
		if case == "tower" then exchange() else host.arrive(tower) end
		tick(); tick()
		check("host checks the link once", asks, 1)
		check("the requested " .. case .. " joins", host.commands[1] and host.commands[1].command, "UNITCOMMAND_ENTER_FORMATION")
		check("link drains", queue.pendingCount(), 0)
	end
	start("stationary")
	host.units[tower].x = 16
	queue.noteUnitEvent(PID, PID, tower); tick()
	check("intermediate step cannot link", asks, 0)
	host.arrive(tower); tick()
	check("arrives on stationary carrier", #host.commands, 1)
	for _, case in ipairs({"wrong", "spent", "gone", "denied", "handoff"}) do
		start(case == "handoff" and "tower" or case)
		exchange(); host.arrive(tower)
		mode = case
		if case == "wrong" then host.units[tower].x, host.units[carrier].x = 14, 14 end
		if case == "spent" then host.units[tower].x, host.units[tower].moves = 16, 0 end
		if case == "gone" then host.units[tower].gone = true end
		for _ = 1, 4 do tick() end
		check("link bounded after " .. case, queue.pendingCount(), 0)
		check("no link after " .. case, #host.commands, 0)
		check("no credit after " .. case, field(lastEvent("orders_queue"), "applied"), 0)
		check("no dependent walk after " .. case, ops(carrier), "")
	end
	for _, case in ipairs({"human", "ordinary", "medic", "refused", "swap_refused"}) do
		start(case)
		check("no new link wait for " .. case, queue.pending[carrier], nil)
	end
	for _, key in ipairs(keys) do rawset(cfg, key, saved[key]) end
	UnitManager.CanStartCommand, UnitCommandTypes = oldCommand, params
	CivvisSolo, UI.HasSentTurnComplete = oldSolo, oldEnd
	reset()
end

-- The Dec 25 and Dec 28 campaign replays plan a Corps with a unit
-- which still has to move next to its partner. The game applies the two
-- commands asynchronously. Use the recorded positions and both controllers.
do
	local cfg
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == "cfg" then cfg = value; break end
	end
	local keys, saved = {"SoloSeat", "SoloNamed", "SoloEmbedded", "CivvisDecides", "OrderQueueGraceTicks", "Hotseat", "Play"}, {}
	for _, key in ipairs(keys) do saved[key] = rawget(cfg, key) end
	local oldSolo, oldEnd = rawget(_G, "CivvisSolo"), UI.HasSentTurnComplete
	local oldApp, oldTurn = rawget(_G, "ExposedMembers"), Game.GetCurrentGameTurn
	local oldCommand, params, distance = UnitManager.CanStartCommand, UnitCommandTypes, Map.GetPlotDistance
	local actor, partner, other = 4521986, 3145740, 1966083
	local mode, asks
	local oldLocal, oldActive = Game.GetLocalPlayer, player.IsTurnActive
	Game.GetLocalPlayer = function() return mode == "other seat" and 1 or PID end
	player.IsTurnActive = function() return mode ~= "inactive" end
	UnitCommandTypes = { PARAM_UNIT_PLAYER = "player", PARAM_UNIT_ID = "unit" }
	CivvisSolo = { seat = PID, channel = { emit = function(_, _, line) LOG[#LOG + 1] = line end },
		person = function() return mode == "human" and PID or 2 end,
		open = function() return mode ~= "handoff" end }
	ExposedMembers = { CivvisSoloApp = true }
	UI.HasSentTurnComplete = function() return mode == "ended" end
	Game.GetCurrentGameTurn = function() return mode == "later" and 8 or 7 end
	Map.GetPlotDistance = function(x, y, a, b)
		local dx, dy = x - math.floor(y/2) - a + math.floor(b/2), y - b
		return math.max(math.abs(dx), math.abs(dy), math.abs(dx + dy))
	end
	UnitManager.CanStartCommand = function(unit, hash, args)
		if hash ~= "UNITCOMMAND_FORM_CORPS" and hash ~= "UNITCOMMAND_FORM_ARMY" then return oldCommand(unit, hash) end
		asks = asks + 1
		local target = host.units[args.unit]
		return mode ~= "denied" and args.player == PID and args.unit == partner and unit:GetID() == actor
			and Map.GetPlotDistance(unit:GetX(), unit:GetY(), target.x, target.y) == 1
	end
	local positions = {
		-- Live T142, civvis-t12-20261229T030926Z-cont1. The partner
		-- reached (28,25) after the host had refused the Corps.
		{ "UNIT_HEAVY_CHARIOT", 29,24, 29,26, 28,25 },
		{ "UNIT_SKIRMISHER", 51,13, 53,12, 52,12 },
		{ "UNIT_IRONCLAD", 21,23, 22,25, 22,24 },
		{ "UNIT_FIELD_CANNON", 23,6, 24,7, 23,7 },
		{ "UNIT_CUIRASSIER", 21,4, 22,5, 21,5 },
		{ "UNIT_CUIRASSIER", 22,5, 21,4, 21,5 },
		{ "UNIT_CUIRASSIER", 17,13, 19,14, 18,13 },
	}
	local function start(case, p, verb, live)
		reset()
		mode, asks, LOG = case, 0, {}
		local kind, x, y, px, py, tx, ty = (table.unpack or unpack)(p or positions[1])
		live = live or case == "live"
		rawset(cfg, "SoloSeat", not live and case ~= "ordinary")
		rawset(cfg, "SoloEmbedded", not live and case ~= "app" and case ~= "legacy")
		rawset(cfg, "SoloNamed", case == "app")
		rawset(cfg, "CivvisDecides", true)
		rawset(cfg, "Play", true)
		rawset(cfg, "Hotseat", not live)
		rawset(cfg, "OrderQueueGraceTicks", 4)
		host.units[actor] = { id = actor, kind = kind, x = x, y = y, moves = 4 }
		host.units[partner] = { id = partner, kind = kind, x = px, y = py, moves = 3 }
		host.units[other] = { id = other, kind = "UNIT_WARRIOR", x = 11, y = 9, moves = 2 }
		if case == "refused" then host.refuse[partner] = { UNITOPERATION_MOVE_TO = true } end
		if case == "wrong kind" then host.units[partner].kind = "UNIT_SCOUT" end
		if case == "far" then tx = tx + 3 end
		if case == "present" then host.units[partner].x, host.units[partner].y = tx, ty end
		local orders = { row(actor, verb or "FORM_CORPS", case == "foreign" and 1 or PID, partner),
			row(other, "MOVE_TO", 11, 10) }
		if case ~= "present" and case ~= "no walk" then table.insert(orders, 1, row(partner, "MOVE_TO", tx, ty)) end
		if case == "tail" then table.insert(orders, row(actor, "MOVE_TO", 50, 13)) end
		applyOrders(player, PID, 7, orders)
		host.arrive(other)
	end
	local function tick() queue.drain(player, PID, 7) end
	for i, p in ipairs(positions) do
		for _, controller in ipairs({"embedded", "app", "live"}) do
			start(controller, p)
			local label = p[1] .. " " .. i .. " " .. controller
			check(label .. " holds the merge", asks, 0)
			check(label .. " waits for the correct unit", field(lastEvent("queue_merge_wait"), "partner"), partner)
			check(label .. " unrelated movement", ops(other), "UNITOPERATION_MOVE_TO")
			tick()
			check(label .. " still walking", asks, 0)
			host.arrive(partner); tick(); tick()
			check(label .. " one check", asks, 1)
			check(label .. " forms once", #host.commands, 1)
			check(label .. " Corps", host.commands[1] and host.commands[1].command, "UNITCOMMAND_FORM_CORPS")
			check(label .. " drains", queue.pendingCount(), 0)
		end
	end
	start("embedded", nil, "FORM_ARMY")
	host.arrive(partner); tick()
	check("army after landing", host.commands[1] and host.commands[1].command, "UNITCOMMAND_FORM_ARMY")
	start("live", nil, "FORM_ARMY")
	check("live Army waits", asks, 0)
	host.arrive(partner); tick(); tick()
	check("live Army once", #host.commands, 1)
	check("live Army after landing", host.commands[1] and host.commands[1].command, "UNITCOMMAND_FORM_ARMY")
	for _, case in ipairs({"inactive", "later", "other seat", "ended", "off", "human", "hotseat",
			"drift", "lost", "timeout", "denied"}) do
		start("live")
		mode = case
		if case ~= "timeout" then host.arrive(partner) end
		if case == "drift" then host.units[actor].y = 22 end
		if case == "lost" then host.units[partner].gone = true end
		if case == "off" then rawset(cfg, "Play", false) end
		if case == "human" then rawset(cfg, "CivvisDecides", false) end
		if case == "hotseat" then rawset(cfg, "Hotseat", true) end
		for _ = 1, 8 do tick() end
		check("live " .. case .. " checks", asks, case == "denied" and 1 or 0)
		check("live " .. case .. " no merge", #host.commands, 0)
		check("live " .. case .. " drains", queue.pendingCount(), 0)
	end
	start("present")
	check("adjacent twins combine immediately", #host.commands, 1)
	start("denied")
	host.arrive(partner); tick(); tick()
	check("host decides the landed merge", asks, 1)
	check("denied merge sends nothing", #host.commands, 0)
	for _, case in ipairs({"handoff", "later", "ended", "lost", "replaced", "changed", "drift", "wrong tile", "timeout", "tail"}) do
		start(case == "tail" and case or "embedded")
		mode = case
		if case ~= "timeout" and case ~= "tail" then host.arrive(partner) end
		if case == "lost" then host.units[partner].gone = true end
		if case == "replaced" then host.units[partner].id = partner + 65536 end
		if case == "changed" then host.units[partner].kind = "UNIT_SCOUT" end
		if case == "drift" then host.units[actor].y = 12 end
		if case == "wrong tile" then host.units[partner].y = 13 end
		for _ = 1, 8 do tick() end
		check(case .. " cannot join", asks, 0)
		check(case .. " sends no merge", #host.commands, 0)
		check(case .. " no dependent walk", ops(actor), "")
		check(case .. " drains", queue.pendingCount(), 0)
	end
	for _, case in ipairs({"ordinary", "legacy", "human", "foreign", "wrong kind", "far", "refused", "no walk"}) do
		start(case)
		check("no merge wait for " .. case, lastEvent("queue_merge_wait"), nil)
		check("no merge queue for " .. case, queue.pending[actor], nil)
	end
	for _, case in ipairs({"foreign", "wrong kind", "far", "refused", "no walk"}) do
		start(case, nil, nil, true)
		check("no live merge wait for " .. case, lastEvent("queue_merge_wait"), nil)
	end
	Game.GetLocalPlayer, player.IsTurnActive = oldLocal, oldActive
	for _, key in ipairs(keys) do rawset(cfg, key, saved[key]) end
	UnitManager.CanStartCommand, UnitCommandTypes, Map.GetPlotDistance = oldCommand, params, distance
	CivvisSolo, UI.HasSentTurnComplete, ExposedMembers, Game.GetCurrentGameTurn = oldSolo, oldEnd, oldApp, oldTurn
	reset()
end

-- Quoted path turn indices come from the two exact archived Deity orders.
-- This fake-host test drives the shipped bridge. It does not model native combat.
do
	local config
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == nil then break end
		if name == "cfg" then config = value; break end
	end
	assert(type(config) == "table")
	local priorDecides, priorHotseat, priorCap = rawget(config, "CivvisDecides"),
		rawget(config, "Hotseat"), rawget(config, "CapMovesToReach")
	local priorTransitions = rawget(config, "ActionTransitions")
	local oldIndex, oldPlot, oldPath = Map.GetPlotIndex, Map.GetPlotByIndex, UnitManager.GetMoveToPathEx
	Map.GetPlotIndex = function(x, y) return y * 100 + x end
	Map.GetPlotByIndex = function(i)
		return { GetX = function() return i % 100 end, GetY = function() return math.floor(i / 100) end }
	end
	local function id(plot) return Map.GetPlotIndex(plot[1], plot[2]) end
	local function tryAttack(name, data)
		reset()
		LOG = {}
		rawset(config, "CivvisDecides", true)
		rawset(config, "Hotseat", data.hotseat == true)
		rawset(config, "CapMovesToReach", true)
		rawset(config, "ActionTransitions", data.transitions == true)
		local uid = data.uid
		local approach = data.want
		local landing = data.cap or approach
		local target = data.target
		local attackReads = 0
		UnitManager.GetMoveToPathEx = function(_, destination)
			if destination == id(approach) then
				if data.cap then
					return { plots = { id(data.origin), id(landing), destination }, turns = { 1, 1, 2 } }
				end
				return { plots = { id(data.origin), destination }, turns = { 1, 1 } }
			end
			if destination == id(target) then
				attackReads = attackReads + 1
				if data.path == "unknown" then return nil end
				if data.path == "missing_turn" then
					return { plots = { id(landing), id(data.step), destination }, turns = { 1, 2 } }
				end
				if data.path == "wrong_destination" then
					return { plots = { id(landing), id(data.step), id({target[1], target[2] + 2}) },
						turns = { 1, 2, 3 } }
				end
				if data.path == "stale_origin" then
					return { plots = { id({landing[1] - 1, landing[2]}), id(data.step), destination },
						turns = { 1, 2, 3 } }
				end
				return { plots = { id(landing), id(data.step), destination }, turns = data.turns }
			end
			return nil
		end
		host.units[uid] = { id = uid, kind = data.kind, x = data.origin[1], y = data.origin[2], moves = data.startMoves }
		applyOrders(player, PID, 7, {
			row(uid, "MOVE_TO", approach[1], approach[2]), row(uid, "ATTACK", target[1], target[2]),
		})
		check(name .. " issued the planned opening leg", #host.ops, 1)
		check(name .. " native landing x", host.ops[1] and host.ops[1].x, landing[1])
		check(name .. " native landing y", host.ops[1] and host.ops[1].y, landing[2])
		host.arrive(uid)
		host.units[uid].moves = data.remaining
		queue.noteUnitEvent(PID, PID, uid)
		queue.drain(player, PID, 7)
		local report, refusal = lastEvent("orders_queue"), lastEvent("strike_capped_path_future")
		check(name .. " reads attack path once", attackReads, 1)
		check(name .. " leaves no waiting queue", queue.pendingCount(), 0)
		check(name .. " sends only legitimate native operations", #host.ops, data.refused and 1 or 2)
		check(name .. " ledger strike exists only if sent", lastEvent("strike") ~= nil, not data.refused)
		check(name .. " bridge-issued strike count", field(report, "strikes_landed"), data.refused and 0 or 1)
		if data.refused then
			check(name .. " refusal is named", (report or ""):find('"capped_melee_path_future":1', 1, true) ~= nil, true)
			check(name .. " refusal names the exact actor", field(refusal, "unit"), uid)
		end
	end

	-- Native exact Courser t135: 0.5 MP at the shortened plot, first forward
	-- step next turn, attack target turn three, no combat witness.
	local dead = { uid = 6553609, kind = "UNIT_COURSER", origin = {34,17}, want = {36,10},
		cap = {36,11}, target = {35,9}, step = {36,10}, turns = {1,2,3},
		startMoves = 7, remaining = 0.5, refused = true }
	tryAttack("Capped Courser future path", dead)
	dead.transitions = true
	tryAttack("Capped Courser with transition evidence", dead)
	dead.transitions = nil
	-- Native exact Robot t221: 2 MP at the shortened plot, took a different
	-- current-turn route to the target, and did 41 damage in the live game.
	local live = { uid = 15990817, kind = "UNIT_GIANT_DEATH_ROBOT", origin = {27,14}, want = {28,7},
		cap = {29,8}, target = {29,6}, step = {29,7}, turns = {1,1,1},
		startMoves = 5, remaining = 2, refused = false }
	tryAttack("Capped Robot same-turn alternate", live)
	local function control(name, change)
		local v = {}
		for key,value in pairs(dead) do v[key] = value end
		v.refused = false
		change(v)
		tryAttack(name,v)
	end
	control("Plain path with current first step", function(v) v.turns={1,1,3} end)
	control("Cap without native route evidence", function(v) v.path="unknown" end)
	control("Cap with malformed path", function(v) v.path="missing_turn" end)
	control("Cap with wrong destination", function(v) v.path="wrong_destination" end)
	control("Cap with a stale route origin", function(v) v.path="stale_origin" end)
	control("Already adjacent despite late occupation", function(v)
		v.target={36,12}; v.step={37,11}
	end)
	control("Unshortened predecessor", function(v) v.cap=nil; v.step={35,10} end)
	control("Hotseat is out of scope", function(v) v.hotseat=true end)
	dead.hotseat, live.hotseat = true, true
	withSoloControllers(config, function(label)
		tryAttack(label .. " capped Courser future path", dead)
		tryAttack(label .. " capped Robot same-turn alternate", live)
	end)
	rawset(config, "CivvisDecides", priorDecides)
	rawset(config, "Hotseat", priorHotseat)
	rawset(config, "CapMovesToReach", priorCap)
	rawset(config, "ActionTransitions", priorTransitions)
	Map.GetPlotIndex, Map.GetPlotByIndex, UnitManager.GetMoveToPathEx = oldIndex, oldPlot, oldPath
end

-- No queued rows: only the landing of the last watched walk may wake the
-- native controller. A completion can arrive before the unit's plot updates.
do
	reset()
	local config
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == nil then break end
		if name == "cfg" then config = value; break end
	end
	assert(type(config) == "table")
	local prev_decides, prev_hotseat = rawget(config, "CivvisDecides"), rawget(config, "Hotseat")
	rawset(config, "CivvisDecides", true)
	rawset(config, "Hotseat", false)
	host.units[10] = { id = 10, kind = "UNIT_ARCHER", x = 1, y = 1, moves = 2 }
	queue.watch(10, { x = 3, y = 1 }, { x = 1, y = 1 }, "MOVE_TO")
	check("watch-only completion at the old plot does not wake", queue.noteUnitEvent(PID, PID, 10), false)
	check("the early completion leaves the watch unready", queue.pending[10].ready, false)
	host.units[10].x = 2
	check("watch-only completion at an intermediate plot does not wake", queue.noteUnitEvent(PID, PID, 10), false)
	host.units[10].x = 3
	check("a rival's same-id completion does not wake", queue.noteUnitEvent(PID, PID + 1, 10), false)
	queue.watch(11, { x = 3, y = 2 }, { x = 1, y = 2 }, "MOVE_TO")
	check("a different unresolved watch prevents the extra tick", queue.noteUnitEvent(PID, PID, 10), false)
	queue.dropWatch(11, queue.pending[11])
	local prev_strikes = CivvisFrames.pendingStrikes
	CivvisFrames.pendingStrikes = { { turn = 7, unit = 12 } }
	check("an unresolved strike prevents the extra tick", queue.noteUnitEvent(PID, PID, 10), false)
	CivvisFrames.pendingStrikes = prev_strikes
	rawset(config, "Hotseat", true)
	check("a hotseat watch keeps its original pacing", queue.noteUnitEvent(PID, PID, 10), false)
	rawset(config, "Hotseat", false)
	check("the final landed watch wakes without queued rows", queue.noteUnitEvent(PID, PID, 10), true)
	check("the matching completion marks the watch ready", queue.pending[10].ready, true)
	queue.drain(player, PID, 7)
	check("the woken drain releases the landed watch", queue.pendingCount(), 0)
	check("an already retired watch cannot wake again", queue.noteUnitEvent(PID, PID, 10), false)
	check("a landing-only wake issues no order", ops(10), "")

	-- Turn 180, 45 movement watches and three queued follow-ups. Thirty
	-- unrelated movement completions can spend the entire wait before
	-- the host publishes the positions of the other units.
	withRivalTurn(config, function(mode)
		reset()
		for id = 1, 45 do
			queue.watch(id, {x=4, y=2}, {x=3, y=2}, "MOVE_TO")
		end
		for id = 1, 3 do queue.push(id, row(id, "RANGE_ATTACK", 5, 2)) end
		local wakes, marked = 0, 0
		for id = 4, 45 do
			if queue.noteUnitEvent(PID, PID, id) then wakes = wakes + 1 end
			if queue.pending[id].ready then marked = marked + 1 end
		end
		check(mode .. " other walks spend no follow-up ticks", wakes, 0)
		check(mode .. " remember all movement notices for the next drain", marked, 42)
		check(mode .. " keep real follow-ups", queue.count, 3)
		check(mode .. " the Archer's own notice still wakes its attack", queue.noteUnitEvent(PID, PID, 1), true)
		check(mode .. " the Archer is ready", queue.pending[1].ready, true)
		check(mode .. " a foreign notice never marks an Archer", queue.noteUnitEvent(PID, PID + 1, 2), false)
		check(mode .. " a foreign notice leaves the watch intact", queue.pending[2].ready, false)
		queue.push(4, row(4, "MOVE_TO", 5, 2))
		check(mode .. " attaching a new row restores a walk's wake", queue.noteUnitEvent(PID, PID, 4), true)
		queue.watch(46, {x=4, y=2}, {x=3, y=2}, "ATTACK")
		check(mode .. " a melee operation keeps its wake", queue.noteUnitEvent(PID, PID, 46), true)
		CivvisSolo.open = function() return false end
		check(mode .. " leave other turn handlers alone", queue.noteUnitEvent(PID, PID, 5), true)
		CivvisSolo.open = function() return true end
		CivvisSolo.person = function() return PID end
		check(mode .. " leave the human's turn alone", queue.noteUnitEvent(PID, PID, 6), true)
	end)
	check("ordinary seats retain movement wakeups", queue.noteUnitEvent(PID, PID, 7), true)
	reset()
	rawset(config, "CivvisDecides", prev_decides)
	rawset(config, "Hotseat", prev_hotseat)
end

-- single-20261225T185725Z-p3 t126. Inquisitor 4718610 still had two
-- steps to take when the host refused Guru 13500468's first order.
do
	local function party()
		reset()
		host.units[41] = { id = 41, kind = "UNIT_INQUISITOR", x = 10, y = 13, moves = 4, damage = 6, faith = 3 }
		host.units[42] = { id = 42, kind = "UNIT_GURU", x = 13, y = 14, moves = 4, heals = 2, faith = 3 }
		host.refuse[42] = {UNITOPERATION_RELIGIOUS_HEAL = true}
	end
	local function orders()
		applyOrders(player, PID, 7, { row(41, "MOVE_TO", 12, 14), row(42, "RELIGIOUS_HEAL") })
	end
	party()
	orders()
	check("a walk and its waiting Guru", queue.pendingCount(), 2)
	queue.drain(player, PID, 7)
	check("a Guru does not heal an empty plot", ops(42), "")
	host.arrive(41)
	host.refuse[42] = nil
	queue.drain(player, PID, 7)
	queue.drain(player, PID, 7)
	check("the Guru heals once when the Inquisitor arrives", ops(42), "UNITOPERATION_RELIGIOUS_HEAL")
	check("the Guru leaves no pending work", queue.pendingCount(), 0)
	check("the wait is recorded for this Guru", field(lastEvent("queue_guru_wait"), "unit"), 42)
	check("the wait ended after two ticks", field(lastEvent("queue_guru_wait_ended"), "waited"), 2)

	party()
	host.refuse[42] = nil
	orders()
	check("a legal heal never waits", ops(42), "UNITOPERATION_RELIGIOUS_HEAL")
	for _, case in ipairs({"healthy", "other faith", "walk refused", "no charges", "no moves",
			"out of range", "unknown faith", "already adjacent"}) do
		party()
		if case == "healthy" then host.units[41].damage = 0
		elseif case == "other faith" then host.units[41].faith = 5
		elseif case == "walk refused" then host.refuse[41] = {UNITOPERATION_MOVE_TO = true}
		elseif case == "no charges" then host.units[42].heals = 0
		elseif case == "no moves" then host.units[42].moves = 0
		elseif case == "unknown faith" then host.units[42].faith = nil
		elseif case == "already adjacent" then host.units[41].x = 12
		else host.units[42].x = 15 end
		orders()
		check("no Guru wait for " .. case, queue.pending[42], nil)
	end
	party()
	applyOrders(player, PID, 7, {row(42, "RELIGIOUS_HEAL"), row(41, "MOVE_TO", 12, 14)})
	check("a later walk is not a dependency", queue.pending[42], nil)
	party()
	orders()
	host.units[41].gone = true
	queue.drain(player, PID, 7)
	check("a lost patient releases the waiting Guru", queue.pendingCount(), 0)
	check("a lost patient cannot force a heal", ops(42), "")
	party()
	applyOrders(player, PID, 7, { row(41, "MOVE_TO", 12, 14), row(42, "RELIGIOUS_HEAL"), row(42, "MOVE_TO", 14, 14) })
	host.arrive(41)
	for _ = 1, 35 do queue.drain(player, PID, 7) end
	check("an arrival cannot override the host's refusal or send the tail", ops(42), "")
	check("a refused heal drains", queue.pendingCount(), 0)
	party()
	orders()
	for _ = 1, 65 do queue.drain(player, PID, 7) end
	check("a stuck Inquisitor cannot hold the Guru", queue.pending[42], nil)
	check("a timeout grants no heal", ops(42), "")

	-- `CivvisQueue.carriedOut`: an early look at the queue sends what is ready
	-- and counts for none of the waiting times.
	local function early() queue.early = true; queue.drain(player, PID, 7) end
	party()
	orders()
	for _ = 1, 65 do early() end
	check("early looks run out no waiting time", queue.pendingCount(), 2)
	check("an early look is not a tick of the walk", queue.pending[41].wait, 0)
	check("nor of the Guru", queue.pending[42].wait, 0)
	check("an early look is used up", queue.early, nil)
	queue.drain(player, PID, 7)
	check("the next tick counts as ever", queue.pending[42].wait, 1)
	host.arrive(41)
	host.refuse[42] = nil
	early()
	early()
	check("the Guru heals on an early look once the walk is over", ops(42), "UNITOPERATION_RELIGIOUS_HEAL")
	check("and once only", queue.pendingCount(), 0)

	-- T117: an adjacent Inquisitor was still at full HP when we
	-- requested its attack. The next board showed 22 damage.
	local function skirmish(case)
		party()
		host.units[41].x, host.units[41].y, host.units[41].damage = 12, 14, 0
		local fight, heal = row(41, "ATTACK", 11, 14), row(42, "RELIGIOUS_HEAL")
		if case == "distant" then host.units[41].x = 10
		elseif case == "other faith" then host.units[41].faith = 5
		elseif case == "soldier" then host.units[41].kind = "UNIT_WARRIOR"
		elseif case == "refused" then host.refuse[41] = { UNITOPERATION_MOVE_TO = true }
		elseif case == "later" then fight, heal = heal, fight end
		applyOrders(player, PID, 7, { fight, heal })
	end
	skirmish()
	check("the Inquisitor has attacked", ops(41), "UNITOPERATION_MOVE_TO")
	check("the Guru waits for combat", queue.pending[42] ~= nil, true)
	queue.drain(player, PID, 7)
	host.units[41].damage, host.refuse[42] = 22, nil
	queue.drain(player, PID, 7)
	queue.drain(player, PID, 7)
	check("one legal heal after the fight", ops(42), "UNITOPERATION_RELIGIOUS_HEAL")
	for _, case in ipairs({"distant", "other faith", "soldier", "refused", "later"}) do
		skirmish(case)
		check("no combat wait for " .. case, queue.pending[42], nil)
	end
	skirmish()
	host.units[41].gone = true
	queue.drain(player, PID, 7)
	check("the lost attacker frees the Guru", queue.pending[42], nil)
	skirmish()
	for _ = 1, 12 do queue.drain(player, PID, 7) end
	check("no damage frees the Guru by poll twelve", queue.pending[42], nil)
	check("a predicted wound earns no heal", ops(42), "")
end

-- single-20261225T060604Z-p2 t84. The Guru's orders came before
-- the 74 HP Apostle's walk, but only its first order went out first.
do
	local function party()
		reset()
		host.units[41] = { id = 41, kind = "UNIT_APOSTLE", x = 11, y = 10, moves = 4, damage = 26, faith = 3 }
		host.units[42] = { id = 42, kind = "UNIT_GURU", x = 8, y = 10, moves = 4, heals = 2, faith = 3 }
		return { row(42, "MOVE_TO", 10, 10), row(42, "RELIGIOUS_HEAL"), row(41, "MOVE_TO", 15, 11) }
	end
	local rows = party()
	applyOrders(player, PID, 7, rows)
	check("only the Guru starts walking", ops(41), "")
	queue.drain(player, PID, 7)
	check("the wounded Apostle waits on its tile", ops(41), "")
	host.arrive(42)
	queue.drain(player, PID, 7)
	queue.drain(player, PID, 7)
	check("the Guru gets to request its heal first", host.ops[2] and host.ops[2].op, "UNITOPERATION_RELIGIOUS_HEAL")
	check("the Apostle walks once after the heal", ops(41), "UNITOPERATION_MOVE_TO")
	check("the Apostle keeps its destination", host.units[41].pendingX, 15)
	check("the Apostle's landing is still watched", queue.pendingCount(), 1)
	host.arrive(41)
	queue.drain(player, PID, 7)
	check("the party leaves no watch", queue.pendingCount(), 0)
	for _, case in ipairs({"different religion", "healthy", "leaves the arrival tile", "stays in reach",
			"later order", "no charges", "no heal", "earlier departure", "walk refused"}) do
		rows = party()
		if case == "different religion" then host.units[41].faith = 8
		elseif case == "healthy" then host.units[41].damage = 0
		elseif case == "leaves the arrival tile" then host.units[41].x = 10
		elseif case == "stays in reach" then rows[3].x = 10
		elseif case == "later order" then rows[4] = row(41, "SPREAD_RELIGION")
		elseif case == "no charges" then host.units[42].heals = 0
		elseif case == "no heal" then table.remove(rows, 2)
		elseif case == "earlier departure" then table.insert(rows, 1, table.remove(rows, 3))
		else host.refuse[42] = {UNITOPERATION_MOVE_TO = true} end
		applyOrders(player, PID, 7, rows)
		check("no wait with " .. case, ops(41), "UNITOPERATION_MOVE_TO")
	end
	for _, case in ipairs({"lost", "stuck", "heal refused", "patient lost", "patient refused"}) do
		rows = party()
		applyOrders(player, PID, 7, rows)
		if case == "lost" then host.units[42] = nil
		elseif case == "heal refused" then
			host.arrive(42)
			host.refuse[42] = {UNITOPERATION_RELIGIOUS_HEAL = true}
		elseif case == "patient lost" then host.units[41] = nil
		elseif case == "patient refused" then
			host.arrive(42)
			host.refuse[41] = {UNITOPERATION_MOVE_TO = true}
		end
		for _ = 1, 65 do
			queue.drain(player, PID, 7)
			if host.units[41] then host.arrive(41) end
		end
		local gone = case == "patient lost" or case == "patient refused"
		check("only its own refusal or loss stops the Apostle: " .. case, ops(41), gone and "" or "UNITOPERATION_MOVE_TO")
		check("the queue drains after " .. case, queue.pendingCount(), 0)
	end
end

-- 1 + 2. Walk then strike: the strike waits for the walk, then fires.
reset()
host.units[10] = { id = 10, kind = "UNIT_ARCHER", x = 1, y = 1, moves = 2 }
applyOrders(player, PID, 7, { row(10, "MOVE_TO", 2, 1), row(10, "RANGE_ATTACK", 4, 1) })
check("first order issued at once", ops(10), "UNITOPERATION_MOVE_TO")
check("strike queued behind the walk", queue.pendingCount(), 1)
check("orders event reports queued", field(lastEvent("orders"), "queued"), 1)
queue.drain(player, PID, 7)
check("strike does not fire before arrival", ops(10), "UNITOPERATION_MOVE_TO")
host.arrive(10)
queue.drain(player, PID, 7)
check("strike fires once the walk arrived", ops(10), "UNITOPERATION_MOVE_TO,UNITOPERATION_RANGE_ATTACK")
check("queue drained", queue.pendingCount(), 0)
check("orders_queue reports the landed strike", field(lastEvent("orders_queue"), "strikes_landed"), 1)

-- A host deactivation event can precede its delayed movement callbacks. The
-- turn-204 capital attack was discarded while its tank was still on the
-- origin, even though the tank reached the attack tile later that tick.
reset()
-- The host has a path for these walks, as it did for the tank. (Without one a
-- settled walk on its origin is `no_path` and is dropped at once.)
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(_, destination)
	return { plots = { 1, destination }, turns = { 0, 1 } }
end
host.units[144] = { id = 144, kind = "UNIT_TANK", x = 5, y = 5, moves = 5 }
applyOrders(player, PID, 7, { row(144, "MOVE_TO", 6, 5), row(144, "ATTACK", 7, 5) })
-- (pid, the event's player id, unit): this call passed the player OBJECT as
-- the id until now, which the queue ignores, so no host event was ever
-- delivered and the two cases below held their follow-up for want of one.
check("the host event is delivered", queue.noteUnitEvent(PID, PID, 144), true)
queue.drain(player, PID, 7)
check("early host event keeps the attack queued", queue.pendingCount(), 1)
check("early host event does not fire the attack", ops(144), "UNITOPERATION_MOVE_TO")
host.arrive(144)
queue.drain(player, PID, 7)
check("late move callback releases the attack", ops(144),
	"UNITOPERATION_MOVE_TO,UNITOPERATION_MOVE_TO")
check("late arrival drains the queue", queue.pendingCount(), 0)
check("late arrival lands the queued strike", field(lastEvent("orders_queue"), "strikes_landed"), 1)

-- The computer seat gets a completion event while the accepted move is
-- still on its origin. The host refuses a second walk without saying why.
do
	local config
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == "cfg" then config = value; break end
	end
	local solo, grace = rawget(config, "SoloSeat"), rawget(config, "OrderQueueGraceTicks")
	local oldPath, oldCan, oldBusy = UnitManager.GetMoveToPathEx, UnitManager.CanStartOperation, UI.IsGameCoreBusy
	local oldResults, oldTypes = rawget(_G, "UnitOperationResults"), rawget(_G, "OperationResultsTypes")
	local oldLocale = rawget(_G, "Locale")
	Locale = { Lookup = tostring }
	UnitOperationResults, OperationResultsTypes = { FAILURE_REASONS = "failure" }, { ALL = 1 }
	UI.IsGameCoreBusy = function() return false end
	local reads
	local function start(single, activity, reason, verb, skipFrame, pathSize)
		reset()
		LOG = {}
		rawset(config, "SoloSeat", single)
		rawset(config, "OrderQueueGraceTicks", 13)
		UnitManager.GetMoveToPathEx, UnitManager.CanStartOperation = oldPath, oldCan
		host.units[156] = { id = 156, kind = "UNIT_ARCHER", x = 4, y = 3, moves = 2, activity = activity }
		local opening = row(156, "MOVE_TO", 5, 3)
		if not skipFrame then opening.frame = 0 end
		applyOrders(player, PID, 7, { opening, row(156, verb or "RANGE_ATTACK", 7, 3) })
		for _ = 1, 4 do queue.drain(player, PID, 7) end
		reads = 0
		UnitManager.GetMoveToPathEx = function()
			reads = reads + 1
			return { plots = pathSize == 1 and {1} or {}, turns = {} }
		end
		UnitManager.CanStartOperation = function()
			if reason then return false, {failure = {reason}} end
			return false
		end
		queue.noteUnitEvent(PID, PID, 156)
		for _ = 5, 8 do queue.drain(player, PID, 7) end
	end
	start(true, "awake")
	check("a Solo walk with no refusal reason still has its shot", queue.pendingCount(), 1)
	check("no shot before the Archer arrives", ops(156), "UNITOPERATION_MOVE_TO")
	check("the in-flight walk has no refusal", lastEvent("move_noop"), nil)
	local atEight = reads
	for _ = 9, 11 do queue.drain(player, PID, 7) end
	check("no repeated path queries while waiting for the callback", reads, atEight)
	host.arrive(156)
	UnitManager.CanStartOperation = oldCan
	queue.drain(player, PID, 7)
	queue.drain(player, PID, 7)
	check("one shot from the intended tile", ops(156), "UNITOPERATION_MOVE_TO,UNITOPERATION_RANGE_ATTACK")
	check("the Solo shot drains", queue.pendingCount(), 0)
	start(true, "hold", nil, "ATTACK")
	for _ = 9, 12 do queue.drain(player, PID, 7) end
	check("a held walk can still arrive", queue.pendingCount(), 1)
	queue.drain(player, PID, 7)
	check("the configured grace still ends an absent move", queue.pendingCount(), 0)
	check("the refusal is logged at expiry", field(lastEvent("queue_follow_up_unlanded"), "tick"), 13)
	check("no attack from the old tile after expiry", ops(156), "UNITOPERATION_MOVE_TO")
	start(false, "awake")
	check("other seats retain the three-tick confirmation", queue.pendingCount(), 0)
	start(true, "awake", "route closed")
	check("an explicit refusal keeps the quick release", queue.pendingCount(), 0)
	start(true, "sentry")
	check("an unrelated activity keeps the quick release", queue.pendingCount(), 0)
	start(true, "awake", nil, nil, true)
	check("the accepted walk must have an issuing frame", queue.pendingCount(), 0)
	start(true, "awake", nil, nil, false, 1)
	check("a nonempty path keeps the usual confirmation", queue.pendingCount(), 0)
	start(true, "awake")
	host.units[156].x = 6
	UnitManager.CanStartOperation = oldCan
	for _ = 9, 14 do queue.drain(player, PID, 7) end
	check("reaching another plot drains without firing", queue.pendingCount(), 0)
	check("another plot never substitutes for the firing tile", ops(156), "UNITOPERATION_MOVE_TO")
	start(true, "awake")
	host.arrive(156)
	host.units[156].moves = 0
	UnitManager.CanStartOperation = oldCan
	queue.drain(player, PID, 7)
	check("arrival without movement cannot release a shot", ops(156), "UNITOPERATION_MOVE_TO")
	-- A Single Player replan saw the old plot of an AT Crew and a Machine Gun
	-- at turn 210. Their moves landed before the next orders were applied.
	-- Neither had another row in the first batch, so each had only a watch.
	local decides, watchTicks = rawget(config, "CivvisDecides"), rawget(config, "WatchLandTicks")
	local idleTicks = rawget(config, "OrderQueueIdleProbeTicks")
	rawset(config, "CivvisDecides", true)
	local function lone(activity, reason, size, noFrame, idle)
		reset()
		LOG = {}
		rawset(config, "OrderQueueIdleProbeTicks", idle or 2)
		UnitManager.GetMoveToPathEx, UnitManager.CanStartOperation = oldPath, oldCan
		host.units[156] = { id = 156, kind = "UNIT_AT_CREW", x = 21, y = 19, moves = 2, activity = activity }
		local opening = row(156, "MOVE_TO", 21, 20)
		if not noFrame then opening.frame = 0 end
		applyOrders(player, PID, 7, { opening })
		reads = 0
		UnitManager.GetMoveToPathEx = function()
			reads = reads + 1
			return { plots = size == 1 and {1} or {}, turns = {} }
		end
		UnitManager.CanStartOperation = function()
			if reason then return false, {failure = {reason}} end
			return false
		end
		for _ = 1, idle or 2 do queue.drain(player, PID, 7) end
	end
	withRivalTurn(config, function(mode)
		rawset(config, "WatchLandTicks", 3)
		lone("awake")
		check(mode .. " keeps the replan off the old tile", queue.pendingCount(), 1)
		local queried = reads
		if queue.pending[156] then queue.pending[156].ready = true end
		queue.drain(player, PID, 7)
		check(mode .. " no repeated path query", reads, queried)
		check(mode .. " still waiting without a second order", queue.pendingCount(), 1)
		host.arrive(156)
		queue.drain(player, PID, 7)
		check(mode .. " landing releases the replan", queue.pendingCount(), 0)
		check(mode .. " no false failure", lastEvent("move_noop"), nil)
		check(mode .. " no substitute step", ops(156), "UNITOPERATION_MOVE_TO")
		lone("hold", nil, nil, false, 5)
		check(mode .. " held unit with a late path result", queue.pendingCount(), 1)
		check(mode .. " no early failure at tick five", lastEvent("move_noop"), nil)
		for _ = 6, 7 do queue.drain(player, PID, 7) end
		check(mode .. " bounded wait still open", queue.pendingCount(), 1)
		queue.drain(player, PID, 7)
		check(mode .. " wait cannot renew itself", queue.pendingCount(), 0)
		check(mode .. " failure once at expiry", field(lastEvent("move_noop"), "ticks"), 8)
		lone("awake")
		host.units[156].moves = 0
		queue.drain(player, PID, 7)
		check(mode .. " spent unit releases immediately", queue.pendingCount(), 0)
		lone("awake")
		host.units[156].x = 22
		queue.drain(player, PID, 7)
		check(mode .. " another plot also invalidates the old position", queue.pendingCount(), 0)
		lone("awake", "route closed")
		check(mode .. " explicit refusal stays quick", queue.pendingCount(), 0)
		lone("sentry")
		check(mode .. " no delay on sentry", queue.pendingCount(), 0)
		lone("awake", nil, 1)
		check(mode .. " one-plot path stays blocked", queue.pendingCount(), 0)
		lone("awake", nil, nil, true)
		check(mode .. " no claim without issuing frame", queue.pendingCount(), 0)
		rawset(config, "CivvisDecides", false)
		lone("awake")
		check(mode .. " no hold outside CIVVIS control", queue.pendingCount(), 0)
		rawset(config, "CivvisDecides", true)
		-- A three-tick extension still named 205 walks that all moved
		-- later in the same turn, including walks observed at tick eight.
		rawset(config, "WatchLandTicks", nil)
		lone("awake")
		local firstReads = reads
		for _ = 3, 10 do queue.drain(player, PID, 7) end
		check(mode .. " busy turn can outlast the landing probe", queue.pendingCount(), 1)
		check(mode .. " busy turn does not rescan", reads, firstReads)
		check(mode .. " no failure in the middle of the batch", lastEvent("move_noop"), nil)
		host.arrive(156)
		queue.drain(player, PID, 7)
		check(mode .. " a busy turn releases on arrival", queue.pendingCount(), 0)
		check(mode .. " delayed move executed once", ops(156), "UNITOPERATION_MOVE_TO")
		lone("hold")
		for _ = 3, 13 do queue.drain(player, PID, 7) end
		check(mode .. " default cannot outlive the grace", queue.pendingCount(), 0)
		check(mode .. " default timeout has a reason", field(lastEvent("move_noop"), "ticks"), 13)
		rawset(config, "WatchLandTicks", 50)
		lone("awake")
		for _ = 3, 12 do queue.drain(player, PID, 7) end
		check(mode .. " watch still open before grace", queue.pendingCount(), 1)
		queue.drain(player, PID, 7)
		check(mode .. " grace beats a longer hold", queue.pendingCount(), 0)
		check(mode .. " one report at grace", field(lastEvent("move_noop"), "ticks"), 13)
		rawset(config, "WatchLandTicks", 0)
		lone("awake")
		check(mode .. " disabled hold", queue.pendingCount(), 0)
		rawset(config, "WatchLandTicks", 3)
		CivvisSolo.open = function() return false end
		lone("awake")
		check(mode .. " closed seat", queue.pendingCount(), 0)
	end)
	lone("awake")
	check("other controllers retain their timing", queue.pendingCount(), 0)
	rawset(config, "WatchLandTicks", watchTicks)
	rawset(config, "OrderQueueIdleProbeTicks", idleTicks)
	rawset(config, "CivvisDecides", decides)
	UnitManager.GetMoveToPathEx, UnitManager.CanStartOperation, UI.IsGameCoreBusy = oldPath, oldCan, oldBusy
	UnitOperationResults, OperationResultsTypes = oldResults, oldTypes
	Locale = oldLocale
	rawset(config, "SoloSeat", solo)
	rawset(config, "OrderQueueGraceTicks", grace)
end

-- A walk the host has NAMED a no-op holds its follow-up three more ticks, not
-- the whole grace. The hold is what saved the tank above (its move arrived a
-- tick after the operation-ended event); its length was the cost:
-- civvis-20261115T085920Z turn 143, a Skirmisher's walk named
-- `hostile_adjacent` at tick 1 and its follow-up then held the frame 8.5 s. Of
-- 21 legs named something other than `no_path` that moved afterwards in the
-- twelve logs of that day, 20 did so within 0.21 s of the name being written.
reset()
host.units[145] = { id = 145, kind = "UNIT_TANK", x = 5, y = 5, moves = 5 }
applyOrders(player, PID, 7, { row(145, "MOVE_TO", 6, 5), row(145, "ATTACK", 7, 5) })
queue.noteUnitEvent(PID, PID, 145)
queue.drain(player, PID, 7)
local named = lastEvent("move_noop") or ""
check("a settled walk that did not move is named at tick 1",
	named:find('"unit":145', 1, true) ~= nil and named:find('"ticks":1', 1, true) ~= nil, true)
check("its follow-up is still held", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
queue.drain(player, PID, 7)
check("…and for the two ticks after", queue.pendingCount(), 1)
check("nothing ran in the meantime", ops(145), "UNITOPERATION_MOVE_TO")
queue.drain(player, PID, 7)
check("three ticks on, still on its origin, the stalled attack is refused", queue.pendingCount(), 0)
check("stalled refusal remains named", (lastEvent("orders_queue") or ""):
	find("queue_prior_not_arrived", 1, true) ~= nil, true)
local refusedRow = lastEvent("queue_follow_up_unlanded") or ""
check("the refusal names its unit", refusedRow:find('"unit":145', 1, true) ~= nil, true)
check("the event's name is not the dispatcher's older refusal reason",
	(lastEvent("queue_prior_refused") or ""), "")
check("…the tick it was released on", refusedRow:find('"tick":4', 1, true) ~= nil, true)
check("…that this was not the grace", refusedRow:find('"at_grace":false', 1, true) ~= nil, true)
check("…and the order that was waiting", refusedRow:find('"next_verb":"ATTACK"', 1, true) ~= nil, true)
check("the attack never ran from the wrong plot", ops(145), "UNITOPERATION_MOVE_TO")
-- The same for a SWAP, which has no attempt on record: the movement the unit
-- had when it was named is what "still has it" is read against.
-- civvis-20261115T102552Z t79: an Archer's SWAP named at tick 3, its FORTIFY
-- refused at tick 30, 5.2 s.
reset()
host.units[148] = { id = 148, kind = "UNIT_ARCHER", x = 5, y = 5, moves = 2 }
applyOrders(player, PID, 7, { row(148, "SWAP", 6, 5), row(148, "ATTACK", 7, 5) })
queue.noteUnitEvent(PID, PID, 148)
queue.drain(player, PID, 7)
check("a swap that did not happen is named", (lastEvent("move_noop") or ""):find('"unit":148', 1, true) ~= nil, true)
check("its follow-up is held at first", queue.pendingCount(), 1)
for _ = 1, 3 do queue.drain(player, PID, 7) end
check("…and refused three ticks on, not at the cap", queue.pendingCount(), 0)
check("…by the grace's name", (lastEvent("orders_queue") or ""):find("queue_prior_not_arrived", 1, true) ~= nil, true)

-- A unit that has spent movement since the request is under way, whatever
-- its plot reads: it keeps the full grace, and the refusal at the grace says so.
reset()
host.units[146] = { id = 146, kind = "UNIT_TANK", x = 5, y = 5, moves = 5 }
applyOrders(player, PID, 7, { row(146, "MOVE_TO", 6, 5), row(146, "ATTACK", 7, 5) })
queue.noteUnitEvent(PID, PID, 146)
queue.drain(player, PID, 7)
host.units[146].moves = 4
for _ = 1, 28 do queue.drain(player, PID, 7) end
check("a unit that spent movement keeps its hold through the grace", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("…and is refused at it", queue.pendingCount(), 0)
check("the grace refusal says it was the grace",
	(lastEvent("queue_follow_up_unlanded") or ""):find('"at_grace":true', 1, true) ~= nil, true)

-- A walk with no host event at all is not named and keeps the grace, as before.
reset()
host.units[147] = { id = 147, kind = "UNIT_TANK", x = 5, y = 5, moves = 5 }
applyOrders(player, PID, 7, { row(147, "MOVE_TO", 6, 5), row(147, "ATTACK", 7, 5) })
for _ = 1, 29 do queue.drain(player, PID, 7) end
check("a walk the host never reported is held only through grace", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("…and refused after it", queue.pendingCount(), 0)
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil

-- 2b. Reaching the requested plot while the host's operation is still active
-- is not settled. Civilization VI can expose the unit at its destination and
-- still ignore a follow-up operation until the path deactivates. Once the
-- destination is reached, the bridge may cancel that landed path through the
-- host's own cancel command and run the dependent order in the same turn.
reset()
host.units[142] = {
	id = 142, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2,
	active_operation = true,
}
applyOrders(player, PID, 7, { row(142, "MOVE_TO", 2, 1), row(142, "FORTIFY") })
queue.drain(player, PID, 7)
check("active operation protects an en-route follow-up", ops(142), "UNITOPERATION_MOVE_TO")
host.arrive(142)
host.allow_cancel = false
queue.drain(player, PID, 7)
check("landed operation waits when cancellation is unavailable", ops(142),
	"UNITOPERATION_MOVE_TO")
check("uncancellable landed operation keeps the queue pending", queue.pendingCount(), 1)
host.allow_cancel = true
queue.drain(player, PID, 7)
check("landed operation is cancelled before the follow-up", host.commands[1]
	and host.commands[1].command, "UNITCOMMAND_CANCEL")
check("cancelled path gets a settlement pass", ops(142), "UNITOPERATION_MOVE_TO")
check("cancelled path keeps follow-up pending", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("follow-up runs after landed operation settles", ops(142),
	"UNITOPERATION_MOVE_TO,UNITOPERATION_FORTIFY")
check("landed-operation queue drains", queue.pendingCount(), 0)

-- A cancel request may be asynchronous too.  Do not turn its successful
-- return into permission to race the still-active operation.
reset()
host.units[143] = {
	id = 143, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2,
	active_operation = true,
}
applyOrders(player, PID, 7, { row(143, "MOVE_TO", 2, 1), row(143, "FORTIFY") })
host.arrive(143)
host.allow_cancel, host.defer_cancel = true, true
queue.drain(player, PID, 7)
check("asynchronous cancellation keeps the follow-up pending", ops(143),
	"UNITOPERATION_MOVE_TO")
check("asynchronous cancellation does not race the follow-up", queue.pendingCount(), 1)
host.deactivate(143)
queue.drain(player, PID, 7)
check("asynchronous cancellation gets a settlement pass", ops(143), "UNITOPERATION_MOVE_TO")
check("asynchronous cancellation keeps follow-up pending", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("follow-up runs after cancellation settles", ops(143),
	"UNITOPERATION_MOVE_TO,UNITOPERATION_FORTIFY")
check("asynchronous cancellation queue drains", queue.pendingCount(), 0)

-- 2c. A path that cannot land this turn holds its follow-up only for the
-- grace period. The host keeps a multi-turn (or leftover) MOVE_TO active until
-- the next turn; the follow-up would be refused as not arrived anyway, so
-- waiting longer only ran the turn into the stall cap (civvis-20261004T083931Z
-- t84: a Scout's queued PILLAGE held the turn 37 s).
reset()
host.units[144] = {
	id = 144, kind = "UNIT_SCOUT", x = 1, y = 1, moves = 2,
	active_operation = true,
}
applyOrders(player, PID, 7, { row(144, "MOVE_TO", 9, 1), row(144, "PILLAGE") })
local graceTicks = 30 -- the agent's OrderQueueGraceTicks default; no config is installed here
for _ = 1, graceTicks - 1 do queue.drain(player, PID, 7) end
check("en-route operation still holds within the grace", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("past the grace an unlanded operation releases its follow-up", queue.pendingCount(), 0)
check("released follow-up is never issued", ops(144), "UNITOPERATION_MOVE_TO")
check("released follow-up is named not-arrived",
	(lastEvent("orders_queue") or ""):find("queue_prior_not_arrived", 1, true) ~= nil, true)

-- 2c'. A follow-up whose walk provably cannot land THIS turn is refused now,
-- with the same `queue_prior_not_arrived` the grace gives (G126-G130: 12-15
-- such queues a game, ~4 s each). Spent movement says so at once; otherwise
-- the host's own path, read once at the probe tick, says it lands on a later
-- turn. A walk whose path lands this turn keeps its hold.
reset()
host.units[160] = { id = 160, kind = "UNIT_KNIGHT", x = 1, y = 1, moves = 2, active_operation = true }
applyOrders(player, PID, 7, { row(160, "MOVE_TO", 9, 1), row(160, "ATTACK", 10, 1) })
queue.drain(player, PID, 7)
check("a walking unit with movement holds its follow-up", queue.pendingCount(), 1)
host.units[160].x, host.units[160].moves = 4, 0
queue.drain(player, PID, 7)
check("spent short of its plot: the follow-up is refused now", queue.pendingCount(), 0)
check("…by the grace's own name",
	(lastEvent("orders_queue") or ""):find("queue_prior_not_arrived", 1, true) ~= nil, true)
check("…and the release is named", (lastEvent("queue_cannot_land") or ""):find('"spent":true', 1, true) ~= nil, true)
check("the follow-up never ran", ops(160), "UNITOPERATION_MOVE_TO")

reset()
Map.GetPlotIndex = function(x, y) return y * 100 + x end
-- Both land this turn when issued (`capToTurn` refuses a walk that does not);
-- 161's path is lost to next turn on the way, which is what the held queues were.
local landTurn = { [161] = 1, [162] = 1 }
UnitManager.GetMoveToPathEx = function(unit, destination)
	return { plots = { 101, destination }, turns = { 1, landTurn[unit.GetID()] } }
end
host.units[161] = { id = 161, kind = "UNIT_KNIGHT", x = 1, y = 1, moves = 2, active_operation = true }
host.units[162] = { id = 162, kind = "UNIT_KNIGHT", x = 4, y = 4, moves = 2, active_operation = true }
applyOrders(player, PID, 7, {
	row(161, "MOVE_TO", 9, 1), row(161, "ATTACK", 10, 1),
	row(162, "MOVE_TO", 6, 4), row(162, "ATTACK", 7, 4),
})
landTurn[161] = 2
-- Both are under way (off their origins), as the held walks were: a unit still
-- on its origin is the no-op path's to answer, not this one's.
host.units[161].x, host.units[162].x = 2, 5
for _ = 1, 7 do queue.drain(player, PID, 7) end
check("no path read before the probe tick", queue.pendingCount(), 2)
queue.drain(player, PID, 7)
check("a path landing next turn releases its follow-up at the probe tick", queue.pendingCount(), 1)
check("…named for its unit", (lastEvent("queue_cannot_land") or ""):find('"unit":161', 1, true) ~= nil, true)
for _ = 1, 2 do queue.drain(player, PID, 7) end
check("a path landing this turn keeps its hold", queue.pendingCount(), 1)
-- 2c-stall. ...until its unit has stood still ten ticks after stepping. 162
-- stepped once (seen on tick 1) and has not changed plot since; the host's
-- path still says it lands this turn. civvis-20261115T101703Z t94: a
-- Crossbowman in an operation, two plots walked, 0.25 movement left, no
-- `queue_cannot_land`, held 4.9 s to the cap. Of 4,717 gaps between a unit's
-- successive steps in one frame, 4,715 were 1.0 s or less.
queue.drain(player, PID, 7)
check("a walk that stepped and then stood ten ticks releases its follow-up", queue.pendingCount(), 0)
check("…named as a stalled walk",
	(lastEvent("queue_follow_up_unlanded") or ""):find('"stalled":true', 1, true) ~= nil, true)
check("…by the grace's own name again",
	(lastEvent("orders_queue") or ""):find("queue_prior_not_arrived", 1, true) ~= nil, true)
check("…and its follow-up never ran", ops(162), "UNITOPERATION_MOVE_TO")

-- A walk that keeps stepping is not stalled, however long it takes, and an
-- awake unit stopped short is released the same way as one in an operation
-- (civvis-20261115T104039Z t28: a War-Cart one plot short, awake, 2 moves
-- left, 6.5 s).
reset()
host.units[163] = { id = 163, kind = "UNIT_KNIGHT", x = 1, y = 1, moves = 4 }
applyOrders(player, PID, 7, { row(163, "MOVE_TO", 9, 1), row(163, "ATTACK", 10, 1) })
for step = 2, 4 do
	host.units[163].x = step
	for _ = 1, 9 do queue.drain(player, PID, 7) end
end
check("a walk still stepping after 27 ticks holds its follow-up", queue.pendingCount(), 1)
host.arrive(163)
queue.drain(player, PID, 7)
-- (A melee ATTACK is the host's MOVE_TO with the attack modifier.)
check("…and the follow-up runs when it lands", ops(163), "UNITOPERATION_MOVE_TO,UNITOPERATION_MOVE_TO")
reset()
host.units[164] = { id = 164, kind = "UNIT_KNIGHT", x = 1, y = 1, moves = 4 }
applyOrders(player, PID, 7, { row(164, "MOVE_TO", 9, 1), row(164, "ATTACK", 10, 1) })
host.units[164].x, host.units[164].moves = 8, 2
for _ = 1, 10 do queue.drain(player, PID, 7) end
check("an awake unit one plot short holds for ten ticks", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("…and is released on the eleventh, not at the cap", queue.pendingCount(), 0)
check("…its strike never fired from the wrong plot", ops(164), "UNITOPERATION_MOVE_TO")
-- A unit that never stepped is not judged by this rule: a whole frame can
-- start late. (2c above holds unit 144, on its origin, to the grace.)
reset()
host.units[165] = { id = 165, kind = "UNIT_KNIGHT", x = 1, y = 1, moves = 4 }
applyOrders(player, PID, 7, { row(165, "MOVE_TO", 9, 1), row(165, "ATTACK", 10, 1) })
for _ = 1, 20 do queue.drain(player, PID, 7) end
check("a unit that has not stepped is not called stalled", queue.pendingCount(), 1)

-- 2c-kept. The cannot-land verdict is kept across the MOVE_TO -> FORTIFY
-- settle pass. civvis-20261115T101703Z t93: `queue_cannot_land` at tick 8,
-- the FORTIFY refused at tick 30, 5.3 s: the settle pass took the tick the
-- one path read happened on, and the verdict was gone on the next.
reset()
landTurn = { [166] = 1 }
UnitManager.GetMoveToPathEx = function(unit, destination)
	return { plots = { 101, destination }, turns = { 1, landTurn[unit.GetID()] } }
end
host.units[166] = { id = 166, kind = "UNIT_KNIGHT", x = 1, y = 1, moves = 2, active_operation = true }
applyOrders(player, PID, 7, { row(166, "MOVE_TO", 9, 1), row(166, "FORTIFY") })
landTurn[166] = 2
for _ = 1, 8 do queue.drain(player, PID, 7) end
check("the verdict is taken at the probe tick", lastEvent("queue_cannot_land") ~= nil, true)
check("…and the settle pass takes that tick", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("…but the follow-up is refused on the next, not at the cap", queue.pendingCount(), 0)
check("…and the fortify never ran", ops(166), "UNITOPERATION_MOVE_TO")
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil

-- 2d. An opening walk the host cannot path is answered a few ticks in, not
-- at the grace: one plot (or none) from `GetMoveToPathEx` means the leg will
-- not happen (civvis-20261004T083931Z: 564 such no-ops held their frame to the
-- 30-tick grace). A walk with a real path keeps waiting, and a host that
-- cannot be asked decides nothing.
reset()
-- Every leg has a path when it is issued (`capToTurn` refuses one without);
-- 145's is gone afterwards, which is what the live no-ops reported.
host.paths = { [145] = 4, [146] = 4 }
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(unit)
	local n = host.paths[unit.GetID()];
	if n == nil then return nil end
	local plots = {};
	for i = 1, n do plots[i] = i end
	return { plots = plots, turns = {} };
end
host.paths[153] = 4
host.units[145] = { id = 145, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
host.units[146] = { id = 146, kind = "UNIT_WARRIOR", x = 4, y = 4, moves = 2 }
host.units[147] = { id = 147, kind = "UNIT_WARRIOR", x = 7, y = 7, moves = 2 }
host.units[153] = { id = 153, kind = "UNIT_WARRIOR", x = 10, y = 10, moves = 2, active_operation = true }
applyOrders(player, PID, 7, {
	row(145, "MOVE_TO", 3, 1), row(146, "MOVE_TO", 6, 4), row(147, "MOVE_TO", 9, 7),
	row(153, "MOVE_TO", 12, 10),
})
-- Both lose their path after issue. 145 sits idle: the host dropped the
-- request (G113: 464 of 525 `cannot_start` no-ops, all `awake`/`sentry`), so
-- it is answered at tick 2. 153 is in an operation, where the stalled-
-- operation release lives, so it waits for the probe tick as before.
host.paths[145], host.paths[153] = 1, 1
queue.drain(player, PID, 7)
check("no probe on the first tick", queue.pendingCount(), 4)
queue.drain(player, PID, 7)
check("a dropped request is answered at tick 2", queue.pendingCount(), 3)
local noop = lastEvent("move_noop") or ""
check("the early no-op is named for its unit", noop:find('"unit":145', 1, true) ~= nil, true)
check("the early no-op reports its tick", noop:find('"ticks":2', 1, true) ~= nil, true)
for _ = 3, 7 do queue.drain(player, PID, 7) end
check("a unit in an operation is not probed early", queue.pendingCount(), 3)
queue.drain(player, PID, 7)
check("…it is answered at the probe tick", queue.pendingCount(), 2)
noop = lastEvent("move_noop") or ""
check("…named for its unit", noop:find('"unit":153', 1, true) ~= nil, true)
check("…at tick 8", noop:find('"ticks":8', 1, true) ~= nil, true)
for _ = 1, 20 do queue.drain(player, PID, 7) end
check("a pathed walk and an unaskable host keep waiting", queue.pendingCount(), 2)
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil
host.paths = nil

-- 2d'. RECORD-ONLY stalled-operation probe (G77: 22 of 23 full-grace
-- `unknown` no-ops sat in ACTIVITY_OPERATION on their origin). At the probe
-- tick, a pathed opening walk still on its origin with its movement intact and
-- an active operation is marked `stall_probe`; it then resolves `stepped` the
-- moment it leaves the origin, or carries `stall_probe` on its grace no-op.
-- A walk that is not in an operation is never marked. Nothing changes the queue.
reset()
host.paths = { [150] = 2, [151] = 2, [152] = 2 }
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(unit)
	local n = host.paths[unit.GetID()];
	if n == nil then return nil end
	local plots = {};
	for i = 1, n do plots[i] = i end
	return { plots = plots, turns = { 0, 1 } };
end
host.units[150] = { id = 150, kind = "UNIT_MUSKETMAN", x = 1, y = 1, moves = 2, active_operation = true }
host.units[151] = { id = 151, kind = "UNIT_MUSKETMAN", x = 4, y = 4, moves = 2, active_operation = true }
host.units[152] = { id = 152, kind = "UNIT_WARRIOR", x = 7, y = 7, moves = 2 }
applyOrders(player, PID, 7, {
	row(150, "MOVE_TO", 2, 1), row(151, "MOVE_TO", 5, 4), row(152, "MOVE_TO", 8, 7),
})
local function countEvents(kind)
	local n = 0
	for _, line in ipairs(LOG) do
		if line:find('"kind":"' .. kind .. '"', 1, true) then n = n + 1 end
	end
	return n
end
local probesBefore = countEvents("stall_probe")
for _ = 1, 8 do queue.drain(player, PID, 7) end
check("both stalled operations are marked at the probe tick", countEvents("stall_probe") - probesBefore, 2)
check("the mark names its tick", (lastEvent("stall_probe") or ""):find('"tick":8', 1, true) ~= nil, true)
check("the mark says it was not released", (lastEvent("stall_probe") or ""):find('"released":false', 1, true) ~= nil, true)
check("the probe changes nothing in the queue", queue.pendingCount(), 3)
host.units[150].x = 2
host.units[150].moves = 1
queue.drain(player, PID, 7)
local resolved = lastEvent("stall_probe_resolved") or ""
check("a stalled operation that steps is resolved stepped", resolved:find('"outcome":"stepped"', 1, true) ~= nil
	and resolved:find('"unit":150', 1, true) ~= nil, true)
check("…with the probe tick and the step tick", resolved:find('"probe_tick":8', 1, true) ~= nil
	and resolved:find('"tick":9', 1, true) ~= nil, true)
for _ = 1, 25 do queue.drain(player, PID, 7) end
local graceNoop
for i = #LOG, 1, -1 do
	if LOG[i]:find('"kind":"move_noop"', 1, true) and LOG[i]:find('"unit":151', 1, true) then graceNoop = LOG[i]; break end
end
check("one that never steps carries its probe on the grace no-op",
	graceNoop ~= nil and graceNoop:find('"stall_probe":8', 1, true) ~= nil, true)
check("a walk not in an operation is never marked",
	(function() for _, l in ipairs(LOG) do if l:find('"kind":"stall_probe"', 1, true) and l:find('"unit":152', 1, true) then return true end end return false end)(), false)
check("each mark resolves once", countEvents("stall_probe_resolved"), 1)
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil
host.paths = nil

-- 2e. WorldInput.lua:884 does not ask for a movement path while the game
-- core is busy. An accepted request can transiently have no queryable path
-- before the host actually walks it; that is not an early no-op verdict.
reset()
host.units[148] = { id = 148, kind = "UNIT_BOMBARD", x = 1, y = 1, moves = 3 }
host.busy, host.path_queries = false, 0
UI.IsGameCoreBusy = function() return host.busy end
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function()
	host.path_queries = host.path_queries + 1
	local plots = host.busy and {} or { 101, 102, 103 }
	return { plots = plots, turns = {} }
end
applyOrders(player, PID, 7, { row(148, "MOVE_TO", 3, 1) })
host.busy = true
local beforeProbe = host.path_queries
local beforeNoop = lastEvent("move_noop")
for _ = 1, 8 do queue.drain(player, PID, 7) end
check("a busy core does not answer the early path probe", host.path_queries, beforeProbe)
check("a busy core keeps the opening watch", queue.pendingCount(), 1)
check("a busy core is not labelled an early no-op", lastEvent("move_noop"), beforeNoop)
host.busy = false
queue.drain(player, PID, 7)
check("the probe is retried when the core is idle", host.path_queries > beforeProbe, true)
check("a restored path keeps waiting for arrival", queue.pendingCount(), 1)
host.arrive(148)
queue.drain(player, PID, 7)
check("the deferred opening watch releases on arrival", queue.pendingCount(), 0)

-- A core that stays busy does not create an unbounded queue: the existing
-- grace/turn cap still owns the terminal answer. Record busy in its evidence
-- so the verdict is not mistaken for an idle host's authoritative no-path.
reset()
host.units[149] = { id = 149, kind = "UNIT_BOMBARD", x = 1, y = 1, moves = 3 }
host.busy = false
applyOrders(player, PID, 7, { row(149, "MOVE_TO", 3, 1) })
host.busy = true
for _ = 1, 30 do queue.drain(player, PID, 7) end
check("a permanently busy opening watch remains bounded", queue.pendingCount(), 0)
check("the bounded verdict records a busy game core",
	(lastEvent("move_noop") or ""):find('"core_busy":true', 1, true) ~= nil, true)
host.busy = false
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil
UI.IsGameCoreBusy = nil

-- 3. A refused first order takes its follow-ups with it, by name.
reset()
host.units[11] = { id = 11, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 2 }
host.refuse[11] = { UNITOPERATION_MOVE_TO = true }
applyOrders(player, PID, 7, { row(11, "MOVE_TO", 6, 5), row(11, "ATTACK", 7, 5) })
check("refused walk issues nothing", ops(11), "")
check("no follow-up queued after a refused first order", queue.pendingCount(), 0)
check("the dropped follow-up is named", (lastEvent("orders") or ""):find("queue_prior_refused", 1, true) ~= nil, true)

-- Native T9 Tomyris t100f0 walked the Knight through (35,7) and
-- (36,6), then attacked a Crossbowman at (36,5). If the second
-- waypoint is refused, the attack must not run from the first tile.
do
	local cfg
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == nil then break end
		if name == "cfg" then cfg = value; break end
	end
	assert(type(cfg) == "table")
	local wasDecides, wasHotseat, wasFallback = rawget(cfg, "CivvisDecides"),
		rawget(cfg, "Hotseat"), rawget(cfg, "MoveFallback")
	rawset(cfg, "CivvisDecides", true)
	rawset(cfg, "Hotseat", false)
	rawset(cfg, "MoveFallback", false)
	local function refusedWaypoint(label)
		reset()
		LOG = {}
		local knight, other = 4259874, 12
		host.units[knight] = { id = knight, kind = "UNIT_KNIGHT", x = 34, y = 7, moves = 5 }
		host.units[other] = { id = other, kind = "UNIT_ARCHER", x = 1, y = 1, moves = 2 }
		local canStart = UnitManager.CanStartOperation
		local secondRefused = false
		UnitManager.CanStartOperation = function(unit, hash, options, params)
			if unit:GetID() == knight and hash == "UNITOPERATION_MOVE_TO"
					and params and params.x == 36 and params.y == 6 then
				secondRefused = true
				return false
			end
			return canStart(unit, hash, options, params)
		end
		applyOrders(player, PID, 7, {
			row(knight, "MOVE_TO", 35, 7), row(knight, "MOVE_TO", 36, 6),
			row(knight, "ATTACK", 36, 5),
			row(other, "MOVE_TO", 2, 1), row(other, "RANGE_ATTACK", 4, 1),
		})
		host.arrive(knight)
		host.arrive(other)
		queue.drain(player, PID, 7)
		check(label .. " queued Knight waypoint refused", secondRefused, true)
		check(label .. " refused waypoint drops the dependent attack", queue.pendingCount(), 0)
		check(label .. " refusal does not interrupt the other unit", ops(other),
			"UNITOPERATION_MOVE_TO,UNITOPERATION_RANGE_ATTACK")
		queue.drain(player, PID, 7)
		check(label .. " dependent attack does not run from the previous plot", ops(knight), "UNITOPERATION_MOVE_TO")
		check(label .. " rejected waypoint is named", field(lastEvent("order_refused"), "unit"), knight)
		check(label .. " skipped tail is counted separately",
			(lastEvent("orders_queue") or ""):find('"queue_prior_refused":1', 1, true) ~= nil, true)
		UnitManager.CanStartOperation = canStart
	end
	refusedWaypoint("native")
	rawset(cfg, "MoveFallback", true) -- Workshop default
	withSoloControllers(cfg, refusedWaypoint)
	rawset(cfg, "CivvisDecides", wasDecides)
	rawset(cfg, "Hotseat", wasHotseat)
	rawset(cfg, "MoveFallback", wasFallback)
end

-- 3b. A refused first order says which unit, where it stood and what it had.
-- The `orders` row only counts refusals by reason.
reset()
LOG = {}
host.units[31] = { id = 31, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 1 }
host.refuse[31] = { UNITOPERATION_MOVE_TO = true }
applyOrders(player, PID, 7, { row(31, "MOVE_TO", 2, 1) })
local refusedRow = lastEvent("order_refused") or ""
check("a refused order is on the log with its unit", field(refusedRow, "unit"), 31)
check("…its verb", field(refusedRow, "verb"), "MOVE_TO")
check("…the plot it was sent to", refusedRow:find('"x":2', 1, true) ~= nil and refusedRow:find('"y":1', 1, true) ~= nil, true)
check("…the movement it had", field(refusedRow, "moves"), 1)
check("…and a reason", (field(refusedRow, "why") or "") ~= "", true)
host.refuse[31] = nil
LOG = {}
applyOrders(player, PID, 7, { row(31, "MOVE_TO", 2, 1) })
check("an accepted order writes no such row", lastEvent("order_refused"), nil)

-- A charge can be refused while the next plan for the unit is current.
-- The walk owns its destination. The follow-up only needs its source frame.
do
	local saved = CivvisFrames.current
	for _, verb in ipairs({"SPREAD_RELIGION", "REMOVE_HERESY", "RELIGIOUS_HEAL"}) do
		reset()
		LOG = {}
		local kind = verb == "RELIGIOUS_HEAL" and "UNIT_GURU"
			or verb == "REMOVE_HERESY" and "UNIT_INQUISITOR" or "UNIT_MISSIONARY"
		host.units[31] = { id = 31, kind = kind, x = 1, y = 1, moves = 4, faith = 3, heals = 2 }
		host.refuse[31] = { ["UNITOPERATION_" .. verb] = true }
		local walk, action = row(31, "MOVE_TO", 2, 1), row(31, verb)
		walk.frame, action.frame, CivvisFrames.current = 0, 0, 0
		applyOrders(player, PID, 7, {walk, action})
		check(verb .. " waits for its walk", lastEvent("order_refused"), nil)
		CivvisFrames.current = 2
		host.arrive(31)
		for _ = 1, 4 do queue.drain(player, PID, 7) end
		local refusal = lastEvent("order_refused") or ""
		check(verb .. " refused while draining", field(refusal, "verb"), verb)
		check(verb .. " records the current frame", field(refusal, "frame"), 2)
		check(verb .. " identifies the original request", field(refusal, "issued_frame"), 0)
		check(verb .. " has no move target", refusal:find('"issued_want"', 1, true), nil)
		LOG = {}
		action.frame = 2
		applyOrders(player, PID, 7, {action})
		check(verb .. " also names a direct refusal", field(lastEvent("order_refused"), "issued_frame"), 2)
		LOG = {}
		action.frame = nil
		applyOrders(player, PID, 7, {action})
		check(verb .. " keeps an unknown frame unknown", field(lastEvent("order_refused"), "issued_frame"), nil)
	end
	CivvisFrames.current = saved
end

-- Bounded per turn (the count is the turn's, so start it afresh here).
reset()
LOG = {}
queue.refusedTurn = nil
local flood = {}
for id = 400, 500 do
	host.units[id] = { id = id, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 1 }
	host.refuse[id] = { UNITOPERATION_MOVE_TO = true }
	flood[#flood + 1] = row(id, "MOVE_TO", 2, 1)
end
applyOrders(player, PID, 7, flood)
local refusedRows = 0
for _, line in ipairs(LOG) do
	if line:find('"kind":"order_refused"', 1, true) then refusedRows = refusedRows + 1 end
end
check("a flood of refusals writes a bounded number of rows", refusedRows, 80)
for id = 400, 500 do host.refuse[id] = nil end

-- 3c. A move the board has already overtaken. A replan board can show a unit
-- on the plot it was leaving; the decider sends the move again, and by the
-- time it is applied the unit is on the plot or has spent its movement.
-- civvis-20261115T120431Z: 26 and 10 of the game's 63 refused unit orders.
reset()
LOG = {}
local frames = rawget(_G, "CivvisFrames")
queue.refusedTurn = nil
host.units[33] = { id = 33, kind = "UNIT_WARRIOR", x = 2, y = 1, moves = 0 }
applyOrders(player, PID, 7, { row(33, "MOVE_TO", 2, 1), row(33, "ATTACK", 3, 1) })
check("a move for a unit already on the plot asks nothing of the host", ops(33), "")
check("…and is not a refusal", lastEvent("order_refused"), nil)
check("…nor counted as one", (lastEvent("orders") or ""):find("move_no_path", 1, true), nil)
check("what was queued behind it is kept", queue.pendingCount(), 1)
host.units[33].moves = 1
queue.drain(player, PID, 7)
check("…and runs", ops(33), "UNITOPERATION_MOVE_TO")
-- A unit with no movement left, in a replan frame: refused by its own name,
-- and the host is not asked for a path.
reset()
LOG = {}
local pathReads = 0
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(unit, destination)
	pathReads = pathReads + 1
	return { plots = { 101, destination }, turns = { 1, 2 } }
end
host.units[34] = { id = 34, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 0 }
frames.current = 1
queue.refusedTurn = nil -- the row bound is the turn's, and 3b spent it
applyOrders(player, PID, 7, { row(34, "MOVE_TO", 2, 1) })
check("a spent unit's move in a replan frame is refused by its own name",
	field(lastEvent("order_refused"), "why"), "move_unit_spent")
check("…with no path read", pathReads, 0)
check("…and nothing asked of the host", ops(34), "")
-- In the first frame the movement read is not trusted for this: the host's
-- own path answers, as before.
frames.current = 0
LOG = {}
applyOrders(player, PID, 7, { row(34, "MOVE_TO", 2, 1) })
check("in the first frame the host's path still answers",
	field(lastEvent("order_refused"), "why"), "move_no_moves_this_turn")
check("…having been asked", pathReads > 0, true)
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil

-- 3d. The replan board waits for a walk the host has ended. The host's event
-- reaches the queue a tick or three before the unit's plot read changes; the
-- watch was dropped at the event and the board exported with the unit still
-- on the plot it had left (28, 75 and 79 first-order walks a game on
-- civvis-20261115T120431Z, 113645Z, 101703Z). (Events are read only while
-- the queue holds a row, so each case has another unit with one.)
local function landing(id)
	reset()
	LOG = {}
	host.units[id] = { id = id, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
	host.units[39] = { id = 39, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 2 }
	applyOrders(player, PID, 7, { row(id, "MOVE_TO", 2, 1), row(39, "MOVE_TO", 6, 5), row(39, "ATTACK", 7, 5) })
	check("landing: the host's event is read", queue.noteUnitEvent(PID, PID, id), true)
end
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(_, destination)
	return { plots = { 1, destination }, turns = { 0, 1 } }
end
landing(35)
queue.drain(player, PID, 7)
check("landing: the watch is held after the host's event", queue.pending[35] ~= nil, true)
queue.drain(player, PID, 7)
check("landing: and on the next tick", queue.pending[35] ~= nil, true)
host.arrive(35)
queue.drain(player, PID, 7)
check("landing: it is dropped the tick the plot read changes", queue.pending[35], nil)
check("landing: the hold says it landed", (lastEvent("queue_landing_hold") or ""):find('"landed":true', 1, true) ~= nil, true)
check("landing: and it was never called a no-op", (lastEvent("move_noop") or ""):find('"unit":35', 1, true), nil)
-- A walk that never shows is given three ticks, no more.
landing(36)
for _ = 1, 3 do queue.drain(player, PID, 7) end
check("landing: three ticks on it is still held", queue.pending[36] ~= nil, true)
queue.drain(player, PID, 7)
check("landing: and released on the fourth", queue.pending[36], nil)
check("landing: the hold says it did not land", (lastEvent("queue_landing_hold") or ""):find('"landed":false', 1, true) ~= nil, true)
-- A walk the host has no path for by the time its event comes is answered
-- at once, as before.
landing(37)
UnitManager.GetMoveToPathEx = function() return { plots = { 1 }, turns = { 0 } } end
queue.drain(player, PID, 7)
queue.drain(player, PID, 7)
check("landing: a walk the path does not land this turn is not held", queue.pending[37], nil)
check("landing: and no hold is on the log", lastEvent("queue_landing_hold"), nil)
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil

-- 4. A queued unit that dies is a named refusal, never a dereference.
reset()
host.units[12] = { id = 12, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 2 }
applyOrders(player, PID, 7, { row(12, "MOVE_TO", 6, 5), row(12, "FORTIFY") })
host.units[12].gone = true
queue.drain(player, PID, 7)
check("gone unit's follow-up refused", queue.pendingCount(), 0)
check("gone unit named", (lastEvent("orders_queue") or ""):find("unit_gone:12", 1, true) ~= nil, true)

-- A removed Missionary and a later Settler shared the same unit slot on
-- a v12 turn-180 save. The manager can return the Settler for the old ID.
do
	local config
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == "cfg" then config = value; break end
	end
	local old, fresh = 1638413, 10878989
	local lookup = UnitManager.GetUnit
	UnitManager.GetUnit = function(pid, id)
		if id == old and not host.units[old] then return lookup(pid, fresh) end
		return lookup(pid, id)
	end
	withRivalTurn(config, function(mode)
		reset()
		host.units[fresh] = { id = fresh, kind = "UNIT_SETTLER", x = 47, y = 31, moves = 2 }
		applyOrders(player, PID, 7, { row(old, "MOVE_TO", 46, 31) })
		check(mode .. " only the ordinary idle Settler hold remains", ops(fresh), "UNITOPERATION_SKIP_TURN")
		check(mode .. " the stale move has no queue", queue.pendingCount(), 0)

		reset()
		host.units[fresh] = { id = fresh, kind = "UNIT_SETTLER", x = 47, y = 31, moves = 2 }
		applyOrders(player, PID, 7, { row(fresh, "MOVE_TO", 46, 31) })
		check(mode .. " the current Settler still moves", ops(fresh), "UNITOPERATION_MOVE_TO")

		-- A unit of the very same type on the expected tile cannot
		-- inherit a queued order either.
		reset()
		host.units[old] = { id = old, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 2 }
		applyOrders(player, PID, 7, { row(old, "MOVE_TO", 6, 5), row(old, "FORTIFY") })
		check(mode .. " the original can start", ops(old), "UNITOPERATION_MOVE_TO")
		host.units[old] = nil
		host.units[fresh] = { id = fresh, kind = "UNIT_WARRIOR", x = 6, y = 5, moves = 1 }
		for _ = 1, 8 do queue.drain(player, PID, 7) end
		check(mode .. " replacement receives no tail", ops(fresh), "")
		check(mode .. " queue closes on replacement", queue.pendingCount(), 0)
		check(mode .. " refusal names the former unit",
			(lastEvent("orders_queue") or ""):find("unit_gone:" .. old, 1, true) ~= nil, true)
	end)
	UnitManager.GetUnit = lookup
	reset()
end

-- 5. A settler's refused found is retried behind its walk and lands.
reset()
host.units[13] = { id = 13, kind = "UNIT_SETTLER", x = 3, y = 3, moves = 2 }
host.refuse[13] = { UNITOPERATION_FOUND_CITY = true }
applyOrders(player, PID, 7, { row(13, "MOVE_TO", 4, 3), row(13, "FOUND_CITY") })
check("found tried first, refused; walk issued", ops(13), "UNITOPERATION_MOVE_TO")
check("found queued behind the walk", queue.pendingCount(), 1)
host.refuse[13] = nil
host.arrive(13)
queue.drain(player, PID, 7)
check("found retried on arrival", ops(13), "UNITOPERATION_MOVE_TO,UNITOPERATION_FOUND_CITY")

-- 5a. The same when the walk is not the settler's first order. A settler that
-- leaves its escort sends EXIT_FORMATION first, so its walk waits in the queue;
-- the found was then dropped without a word (single-20261224T122015Z p1 t34, t38).
do
	local canStart = UnitManager.CanStartCommand
	local exits = true
	UnitManager.CanStartCommand = function(unit, hash)
		if hash == "UNITCOMMAND_EXIT_FORMATION" then return exits end
		return canStart(unit, hash)
	end
	local function leaveWalkFound()
		reset()
		host.units[13] = { id = 13, kind = "UNIT_SETTLER", x = 3, y = 3, moves = 2 }
		applyOrders(player, PID, 7, {
			row(13, "EXIT_FORMATION"), row(13, "MOVE_TO", 4, 3), row(13, "FOUND_CITY", 4, 3) })
	end
	leaveWalkFound()
	check("found behind a queued walk: the escort is left first", host.commands[1] and host.commands[1].command, "UNITCOMMAND_EXIT_FORMATION")
	check("found behind a queued walk: no early refusal", field(lastEvent("orders"), "refused"), 0)
	check("found behind a queued walk: walk and found both wait", queue.pendingCount(), 2)
	queue.drain(player, PID, 7)
	check("found behind a queued walk: the walk goes out alone", ops(13), "UNITOPERATION_MOVE_TO")
	queue.drain(player, PID, 7)
	check("found behind a queued walk: no found before it arrives", ops(13), "UNITOPERATION_MOVE_TO")
	host.arrive(13)
	queue.drain(player, PID, 7)
	check("found behind a queued walk: it founds on arrival", ops(13), "UNITOPERATION_MOVE_TO,UNITOPERATION_FOUND_CITY")
	check("found behind a queued walk: nothing is left", queue.pendingCount(), 0)
	-- An escort the host will not let go refuses the walk, and the found with it.
	exits = false
	leaveWalkFound()
	check("found behind a refused first order: nothing waits", queue.pendingCount(), 0)
	check("found behind a refused first order: nothing is sent", ops(13), "")
	check("a refused exit holds both the move and the founding", field(lastEvent("orders"), "queue_prior_refused"), 2)
	-- A found refused where the settler already stands has no walk to wait for.
	exits = true
	reset()
	host.units[13] = { id = 13, kind = "UNIT_SETTLER", x = 4, y = 3, moves = 2 }
	host.refuse[13] = { UNITOPERATION_FOUND_CITY = true }
	applyOrders(player, PID, 7, { row(13, "EXIT_FORMATION"), row(13, "FOUND_CITY", 4, 3) })
	check("found refused in place is not asked again", queue.pendingCount(), 0)
	UnitManager.CanStartCommand = canStart
end

do
	-- Workshop opening, seat 3. The Settler moved and the city
	-- appeared at (46,16) in the very next look at turn one.
	local function walk(x, blocked)
		reset()
		host.units[13] = { id = 13, kind = "UNIT_SETTLER", x = 46, y = 15, moves = 2 }
		if blocked then host.refuse[13] = { UNITOPERATION_MOVE_TO = true } end
		applyOrders(player, PID, 7, { row(13, "MOVE_TO", 46, 16), row(13, "FOUND_CITY", x, 16) })
	end
	walk(46)
	check("opening: the Settler is still walking", ops(13), "UNITOPERATION_MOVE_TO")
	check("opening: no off-site refusal before arriving", field(lastEvent("orders"), "refused"), 0)
	check("opening: both authored orders counted", lastEvent("orders"):find('"seen_by":{"unit":2}', 1, true) ~= nil, true)
	check("opening: a single founding waits", queue.pendingCount(), 1)
	host.arrive(13)
	queue.drain(player, PID, 7)
	check("opening: found exactly once", ops(13), "UNITOPERATION_MOVE_TO,UNITOPERATION_FOUND_CITY")
	walk(45)
	check("different site keeps the original check", field(lastEvent("orders"), "found_off_site"), 1)
	walk(46, true)
	check("a blocked walk holds the founding", field(lastEvent("orders"), "queue_prior_refused"), 1)
	check("a blocked walk leaves no founding", queue.pendingCount(), 0)
	check("a blocked walk sends nothing", ops(13), "")
	local steps = {row(13, "MOVE_TO", 46, 16), row(13, "FOUND_CITY", 46, 16)}
	host.units[13].y = 16
	check("already on the site tries the early pass", queue.foundFollowsWalk(PID, steps, 2), false)
	host.units[13].y = 15
	steps[3] = row(13, "FOUND_CITY", 46, 16)
	check("duplicate founding keeps the original check", queue.foundFollowsWalk(PID, steps, 2), false)
	steps[3], steps[2].x = nil, nil
	check("an incomplete site keeps the original check", queue.foundFollowsWalk(PID, steps, 2), false)
	local cfg
	for i = 1, 100 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == "cfg" then cfg = value; break end
	end
	local saved = rawget(cfg, "OrderQueue")
	rawset(cfg, "OrderQueue", false)
	walk(46)
	check("queue off keeps the original check", field(lastEvent("orders"), "found_off_site"), 1)
	check("queue off leaves no follow-up order", queue.count, 0)
	rawset(cfg, "OrderQueue", saved)
end

-- 5b. A target-specific ranged refusal is named with the host's probe and
-- the unit state read at the same instant. A generic RANGE_ATTACK counter
-- cannot distinguish a stale target/LOS decision from an actuation mismatch.
reset()
host.units[20] = { id = 20, kind = "UNIT_ARCHER", x = 8, y = 8, moves = 2, attacks = 1 }
host.refuse[20] = { UNITOPERATION_RANGE_ATTACK = true }
applyOrders(player, PID, 7, { row(20, "RANGE_ATTACK", 10, 8) })
check("refused ranged shot issues nothing", ops(20), "")
local refusedRange = lastEvent("range_attack_refused") or ""
check("ranged refusal names unit", refusedRange:find('"unit":20', 1, true) ~= nil, true)
check("ranged refusal names target", refusedRange:find('"x":10', 1, true) ~= nil, true)
check("ranged refusal samples moves", refusedRange:find('"moves":2', 1, true) ~= nil, true)
check("ranged refusal carries host probe", refusedRange:find('"why":"', 1, true) ~= nil, true)

-- 6. Spent movement refuses what needs it, by name.
reset()
host.units[14] = { id = 14, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 1 }
applyOrders(player, PID, 7, { row(14, "MOVE_TO", 6, 5), row(14, "ATTACK", 7, 5) })
host.arrive(14) -- moves -> 0
queue.drain(player, PID, 7)
check("strike with no movement left refused", ops(14), "UNITOPERATION_MOVE_TO")
check("named queue_no_moves", (lastEvent("orders_queue") or ""):find("queue_no_moves", 1, true) ~= nil, true)

-- 6b. A move that never reaches its target refuses every dependent follow-up.
-- This is the builder failure seen in the live Civ VI trace: the host ended the
-- MOVE_TO at the origin, then the queued IMPROVE was evaluated on the city
-- centre instead of the farm tile CIVVIS had planned.
reset()
host.units[141] = { id = 141, kind = "UNIT_BUILDER", x = 5, y = 5, moves = 1 }
applyOrders(player, PID, 7, { row(141, "MOVE_TO", 6, 5), row(141, "IMPROVE:IMPROVEMENT_FARM") })
check("stop-short move issues only the opening walk", ops(141), "UNITOPERATION_MOVE_TO")
host.units[141].moves = 0 -- the host ended the move without reaching (6, 5)
queue.drain(player, PID, 7)
check("stop-short move never improves the origin", ops(141), "UNITOPERATION_MOVE_TO")
check("stop-short follow-up is named", (lastEvent("orders_queue") or ""):find("queue_prior_not_arrived", 1, true) ~= nil, true)
check("stop-short follow-up is removed", queue.pendingCount(), 0)

-- 7. The stall cap gives up by name.
reset()
host.units[15] = { id = 15, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 2 }
applyOrders(player, PID, 7, { row(15, "MOVE_TO", 6, 5), row(15, "ATTACK", 7, 5) })
queue.giveUp(7)
check("give-up empties the queue", queue.pendingCount(), 0)
check("give-up named queue_stalled", (lastEvent("orders_queue") or ""):find("queue_stalled", 1, true) ~= nil, true)

-- 8. CIVVIS owns movement: both a soldier beside a hostile and one far away
-- hold until the planner gives either one an explicit destination.
--
-- ⚠⚠⚠ THIS ONCE ASSERTED THE HELD SOLDIER GOT NOTHING, AND NOTHING IS WHAT
-- BLOCKED THE TURN. Civilization VI will not end a turn while a unit still
-- awaits orders, so a soldier CIVVIS did not mention had no disposition at
-- all. Measured 2026-08-28, run
-- civvis-20260828T161408Z at turn 105 with five such units:
-- blocked(ENDTURN_BLOCKING_UNITS) -> dismissed(forced) -> residual_unblock ->
-- blocked, repeating until the wedge watchdog killed a game that had reached
-- seven cities. Held means HELD, which is an order the engine accepts.
reset()
host.units[16] = { id = 16, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 2 }   -- near
host.units[17] = { id = 17, kind = "UNIT_WARRIOR", x = 30, y = 30, moves = 2 } -- far
applyOrders(player, PID, 7, {})
check("near soldier is given a holding order", ops(16), "UNITOPERATION_FORTIFY")
check("far soldier is given a holding order", ops(17), "UNITOPERATION_FORTIFY")
check("orders event counts every unmentioned hold",
      field(lastEvent("orders"), "unmentioned_held"), 2)
check("every unmentioned hold is accepted",
      field(lastEvent("orders"), "unmentioned_held_applied"), 2)

-- 8b. An unmentioned CIVILIAN is held with SKIP_TURN — a settler that wanders
-- never founds — but exclusion is not a disposition. Civilization
-- VI will not end a turn while any unit awaits orders, civilian included, so it
-- has to be told to skip. Seven of the nineteen ENDTURN_BLOCKING_UNITS turns in
-- run civvis-20260828T165926Z had an unordered civilian on them.
reset()
host.units[18] = { id = 18, kind = "UNIT_SETTLER", x = 40, y = 40, moves = 2 }
host.units[19] = { id = 19, kind = "UNIT_BUILDER", x = 41, y = 41, moves = 2 }
applyOrders(player, PID, 7, {})
check("idle settler is told to skip", ops(18), "UNITOPERATION_SKIP_TURN")
check("idle builder is told to skip", ops(19), "UNITOPERATION_SKIP_TURN")
check("the orders event counts both", field(lastEvent("orders"), "civilians_skipped"), 2)

-- 9. Governor assignment is a player operation, not a synchronous mutation.
-- Replan frames see the old roster until the host exports the next turn; the
-- bridge must avoid stacking identical requests while preserving that retry.
reset()
host.cities[42] = true
local applyOrder = rawget(_G, "CivvisApplyOrder")
local governorRow = { kind = "governor_assign", subject = 42,
	verb = "GOVERNOR_THE_MERCHANT", x = PID }
local assigned, assignedWhy = applyOrder(player, PID, governorRow, 7)
check("first governor assignment is submitted", assigned, true)
check("first governor assignment has no refusal", assignedWhy, "GOVERNOR_THE_MERCHANT")
local duplicate, duplicateWhy = applyOrder(player, PID, governorRow, 7)
check("same-turn governor assignment is held", duplicate, false)
check("same-turn governor refusal is named", duplicateWhy, "governor_assign_pending")
check("same-turn governor request is submitted once", #host.governor_requests, 1)
local retried = applyOrder(player, PID, governorRow, 8)
check("unassigned governor retries next turn", retried, true)
check("next-turn governor request is submitted", #host.governor_requests, 2)

-- A queued repair belongs to the plot and frame at native actuation, not to
-- the Builder's initial plot or the current frame when a later tick wakes it.
do
	reset()
	frames.reset()
	LOG = {}
	local oldPlot, oldRequest, oldImprovements = Map.GetPlot, UnitManager.RequestOperation, GameInfo.Improvements
	local pillaged = true
	GameInfo.Improvements = { [17] = { ImprovementType = "IMPROVEMENT_MINE" } }
	Map.GetPlot = function(x, y)
		if x ~= 12 or y ~= 8 then return nil end
		return {
			GetImprovementType = function() return 17 end,
			IsImprovementPillaged = function() return pillaged end,
		}
	end
	UnitManager.RequestOperation = function(unit, hash, ...)
		if hash == "UNITOPERATION_REPAIR" then
			assert(select("#", ...) == 0, "repair uses the two-argument host call")
			pillaged = false
		end
		return oldRequest(unit, hash, ...)
	end
	host.units[44] = { id = 44, kind = "UNIT_BUILDER", x = 11, y = 8, moves = 2 }
	local repair = row(44, "REPAIR")
	repair.frame = 3
	applyOrders(player, PID, 7, { row(44, "MOVE_TO", 12, 8), repair })
	check("no repair witness while the walk is still pending", lastEvent("repair_result"), nil)
	host.arrive(44)
	queue.drain(player, PID, 7)
	local result = lastEvent("repair_result") or ""
	check("repair witnesses the reached plot", field(result, "x"), 12)
	check("repair retains the issued frame", field(result, "frame"), 3)
	check("repair witnesses the original improvement", field(result, "improvement"), "IMPROVEMENT_MINE")
	check("successful repair witnesses damage clearing", result:find('"repaired":true', 1, true) ~= nil, true)
	check("a synchronous repair needs no wait", frames.pendingSpend, nil)
	pillaged = true
	host.refuse[44] = { UNITOPERATION_REPAIR = true }
	local refused = applyOrder(player, PID, repair, 7)
	local failedResult = lastEvent("repair_result") or ""
	check("repair refusal does not submit", refused, false)
	check("repair receipt records a named host refusal", field(failedResult, "why"), "cannot_REPAIR")
	check("repair refusal cannot witness a repair", failedResult:find('"repaired":false', 1, true) ~= nil, true)
	check("a refused repair needs no wait", frames.pendingSpend, nil)

	-- A walk can drain in the same callback that asks for the repair.
	-- Keep the last move off the next board until the host spends it.
	UnitManager.RequestOperation = oldRequest
	withSoloControllers(CivvisControlConfig, function(mode)
		reset()
		frames.reset()
		host.units[44] = { id = 44, kind = "UNIT_BUILDER", x = 11, y = 8, moves = 2 }
		applyOrders(player, PID, 7, { row(44, "MOVE_TO", 12, 8), row(44, "REPAIR", 12, 8) })
		check(mode .. " the walk alone starts no repair wait", frames.pendingSpend, nil)
		host.arrive(44)
		queue.drain(player, PID, 7)
		check(mode .. " replan waits on the reached plot",
			frames.pendingSpend and frames.spendingSettled(PID), false)
		host.units[44].moves = 0
		check(mode .. " spent movement frees the board",
			frames.pendingSpend and frames.spendingSettled(PID), true)
	end)
	frames.reset()
	host.units[44].moves = 1
	assert(applyOrder(player, PID, repair, 7))
	for poll = 1, 3 do
		check("a stalled repair holds at most two polls, poll " .. poll,
			frames.pendingSpend and frames.spendingSettled(PID), poll == 3)
	end
	check("an expired repair leaves no wait", frames.pendingSpend, nil)
	Map.GetPlot, UnitManager.RequestOperation, GameInfo.Improvements = oldPlot, oldRequest, oldImprovements
end

-- A completed final move must wake a previously requested end turn even
-- after all queued follow-ups were drained. No game-core publish is required.
local settledTickCalls = 0
for i = 1, 20 do
    local name = debug.getupvalue(queue.onUnitSettled, i)
    if name == "tick" then
        debug.setupvalue(queue.onUnitSettled, i, function() settledTickCalls = settledTickCalls + 1 end)
    elseif name == "ensureStarted" then
        debug.setupvalue(queue.onUnitSettled, i, function() end)
    elseif name == nil then break end
end
queue.count = 0
local requested = {}
UI.RequestAction = function(...)
    local action, parameters = ...
    requested[#requested + 1] = { action = action, parameters = parameters, argc = select("#", ...) }
end
ActionTypes = { ACTION_ENDTURN = "end_turn" }
local parameters = { REASON = "UserForced" }
queue.requestEndTurn(7, parameters)
check("end-turn submission arms settlement retry", queue.endTurnRetryTurn, 7)
check("end-turn action reaches host", requested[1].action, "end_turn")
check("forced request parameters survive", requested[1].parameters, parameters)
queue.requestEndTurn(7)
check("ordinary request keeps the single-argument host signature", requested[2].argc, 1)

-- A completed request is still pending in the host while movement callbacks
-- and other UI ticks arrive. Match ActionPanel's automatic-end-turn guard.
UI.HasSentTurnComplete = function() return true end
queue.requestEndTurn(8)
queue.requestEndTurn(8, parameters)
check("pending completion suppresses ordinary and forced duplicates", #requested, 2)
check("suppressed requests do not replace the retry turn", queue.endTurnRetryTurn, 7)
UI.HasSentTurnComplete = function() return false end
queue.requestEndTurn(7)
check("host rejection or cleared completion permits retry", #requested, 3)
check("retry preserves ordinary host signature", requested[3].argc, 1)
UI.HasSentTurnComplete = nil
queue.requestEndTurn(7, parameters)
check("older hosts without the completion query retain submission", #requested, 4)
check("fallback preserves forced parameters", requested[4].parameters, parameters)
-- A host that repeatedly clears its completion flag must not be flooded by
-- settlement/blocker callbacks in the same small wall-clock interval.
local now = 100
UI.GetElapsedTime = function() return now end
UI.HasSentTurnComplete = function() return false end
local before = #requested
queue.requestEndTurn(7)
for i = 1, 100 do queue.requestEndTurn(7, parameters) end
check("one native request during a callback burst", #requested - before, 1)
local deferredLogs = 0
for _, line in ipairs(LOG) do
    if line:find('"kind":"end_turn_retry_deferred"', 1, true) then deferredLogs = deferredLogs + 1 end
end
check("callback burst emits one diagnostic", deferredLogs, 1)
now = 100.24
queue.requestEndTurn(7)
check("retry waits through the bounded interval", #requested - before, 1)
now = 100.25
queue.requestEndTurn(7, parameters)
check("rejected completion can retry after quarter second", #requested - before, 2)
check("delayed forced request keeps parameters", requested[#requested].parameters, parameters)
queue.requestEndTurn(8)
check("a new turn does not inherit retry delay", #requested - before, 3)
now = 10
queue.requestEndTurn(8)
check("a reset native clock cannot strand a turn", #requested - before, 4)
UI.GetElapsedTime = function() error("clock unavailable") end
queue.requestEndTurn(8)
check("missing native clock keeps the existing fallback", #requested - before, 5)
UI.GetElapsedTime = function() return 0/0 end
queue.requestEndTurn(8)
check("invalid clock keeps fallback", #requested - before, 6)
UI.GetElapsedTime = nil
queue.requestEndTurn(7)
queue.onUnitSettled(PID, 10)
check("final settled move retries requested turn with empty queue", settledTickCalls, 1)
queue.onUnitSettled(PID + 1, 10)
check("rival movement cannot retry our turn", settledTickCalls, 1)
queue.endTurnRetryTurn = 6
queue.onUnitSettled(PID, 10)
check("old-turn request cannot trigger a new-turn tick", settledTickCalls, 1)
queue.endTurnRetryTurn = nil
queue.onUnitSettled(PID, 10)
check("movement before any end-turn request adds no tick", settledTickCalls, 1)
queue.count = 1
queue.pending[10] = { ready = false }
queue.onUnitSettled(PID, 10)
check("queued follow-up still ticks without an end-turn request", settledTickCalls, 2)
check("queued follow-up is marked ready", queue.pending[10].ready, true)

-- The visible HUD can wake the actual controller entry point even when no
-- game-core or unit-completion callback arrives. Normal ticks suppress it.
local pulseCalls = 0
local pulseCfg = { CivvisDecides = true }
local pulseUpvalues = {}
for i = 1, 30 do
    local name = debug.getupvalue(queue.onUiPulse, i)
    if name == nil then break end
    pulseUpvalues[name] = i
    if name == "tick" then
        debug.setupvalue(queue.onUiPulse, i, function()
            pulseCalls = pulseCalls + 1
            queue.controllerTicks = (queue.controllerTicks or 0) + 1
        end)
    elseif name == "cfg" then
        debug.setupvalue(queue.onUiPulse, i, pulseCfg)
    end
end
queue.controllerTicks = 5; queue.lastUiTick = nil
queue.onUiPulse("TopPanel")
check("first pulse observes normal controller activity", pulseCalls, 0)
check("first HUD clock is attributed", (lastEvent("controller_clock") or ""):find('"source":"TopPanel"', 1, true) ~= nil, true)
queue.controllerTicks = 6
queue.onUiPulse()
check("normal controller activity suppresses fallback", pulseCalls, 0)
queue.onUiPulse("TopPanel")
check("quiet interval wakes controller without game-core events", pulseCalls, 1)
check("wakeup records its clock", (lastEvent("controller_wake") or ""):find('"source":"TopPanel"', 1, true) ~= nil, true)
queue.onUiPulse()
check("continued quiet intervals remain recoverable", pulseCalls, 2)
pulseCfg.Play = false
queue.onUiPulse()
check("disabled play prevents fallback", pulseCalls, 2)
pulseCfg.Play = true; pulseCfg.CivvisDecides = false
queue.onUiPulse()
check("standalone harness has no CivVis heartbeat", pulseCalls, 2)
pulseCfg.CivvisDecides = true
debug.setupvalue(queue.onUiPulse, pulseUpvalues.inTick, true)
queue.onUiPulse("DiplomacyActionView")
check("reentrant pulse cannot wake controller", pulseCalls, 2)
check("reentrant rejection is observable", (lastEvent("controller_clock") or ""):find('"disposition":"in_tick"', 1, true) ~= nil, true)
local rejectedLogCount = #LOG
for i = 1, 120 do queue.onUiPulse("DiplomacyActionView") end
check("rejected clock cannot keep the watchdog alive with repeated logs", #LOG, rejectedLogCount)
debug.setupvalue(queue.onUiPulse, pulseUpvalues.inTick, false)
debug.setupvalue(queue.onUiPulse, pulseUpvalues.finished, true)
queue.onUiPulse()
check("finished game cannot be woken", pulseCalls, 2)
debug.setupvalue(queue.onUiPulse, pulseUpvalues.finished, false)
Game.GetLocalPlayer = function() return -1 end
queue.onUiPulse()
check("no local seat cannot be woken", pulseCalls, 2)

-- A currently refused ranged shot may depend on another unit's already
-- planned departure. Use the production dispatcher and drain, not a copy of
-- their scheduling. The fake eligibility answer is controlled explicitly;
-- these cases do not assert that stacking universally forbids real shots.
do
	local oldUnits, oldCan, oldLocal = GameInfo.Units, UnitManager.CanStartOperation, Game.GetLocalPlayer
	local oldAwake = ActivityTypes.ACTIVITY_AWAKE
	ActivityTypes.ACTIVITY_AWAKE = "awake"
	-- Clock tests above planted a synthetic pending sentinel without rows.
	queue.pending = {}
	GameInfo.Units = {
		UNIT_ARCHER = {UnitType = "UNIT_ARCHER", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 15, RangedCombat = 25},
		UNIT_WARRIOR = {UnitType = "UNIT_WARRIOR", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 20, RangedCombat = 0},
		UNIT_SETTLER = {UnitType = "UNIT_SETTLER", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_CIVILIAN", Combat = 0, RangedCombat = 0},
		UNIT_GALLEY = {UnitType = "UNIT_GALLEY", Domain = "DOMAIN_SEA", FormationClass = "FORMATION_CLASS_NAVAL", Combat = 30, RangedCombat = 0},
	}
	Game.GetLocalPlayer = function() return PID end
	local shotCan, primaryProbe = false, false
	UnitManager.CanStartOperation = function(unit, hash, ...)
		if hash == "UNITOPERATION_RANGE_ATTACK" then
			if not primaryProbe then
				assert(select('#', ...) == 2, "ranged eligibility uses nil plus the actual params")
				primaryProbe = true
			end -- The existing refusal-reason observer also probes other signatures.
			if shotCan == "throw" then error("unavailable native query") end
			return shotCan
		end
		return oldCan(unit, hash, ...)
	end
	local function fresh()
		reset(); LOG = {}; shotCan = false; primaryProbe = false
		host.units[1441803] = {id = 1441803, kind = "UNIT_ARCHER", x = 3, y = 26, moves = 2, activity = "awake"}
		host.units[1310732] = {id = 1310732, kind = "UNIT_WARRIOR", x = 3, y = 26, moves = 2}
	end
	local shot = function() return row(1441803, "RANGE_ATTACK", 2, 26) end
	local leave = function() return row(1310732, "MOVE_TO", 2, 25) end
	local held = function() return lastEvent("queue_ranged_departure_wait") ~= nil end

	fresh()
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: opening refused shot is queued without an operation", ops(1441803), "")
	check("departure: planner's existing move is requested unchanged", ops(1310732), "UNITOPERATION_MOVE_TO")
	check("departure: wait is observed", held(), true)
	queue.drain(player, PID, 7)
	check("departure: shot waits for actual separation", ops(1441803), "")
	host.arrive(1310732); shotCan = true
	queue.drain(player, PID, 7)
	check("departure: separated shot uses the ordinary native handler", ops(1441803), "UNITOPERATION_RANGE_ATTACK")
	check("departure: release drains both dependencies", queue.pendingCount(), 0)
	check("departure: no initial refusal poisons the planner pair", lastEvent("range_attack_refused"), nil)
	check("departure: release is observed", lastEvent("queue_ranged_departure_released") ~= nil, true)

	fresh(); shotCan = true
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: currently legal shot stays first", host.ops[1].op, "UNITOPERATION_RANGE_ATTACK")
	check("departure: legal co-located shot is not delayed", held(), false)

	fresh()
	host.units[1310733] = {id = 1310733, kind = "UNIT_WARRIOR", x = 3, y = 26, moves = 2}
	applyOrders(player, PID, 7, {shot(), leave(), row(1310733, "MOVE_TO", 4, 26)})
	host.arrive(1310732); shotCan = true
	queue.drain(player, PID, 7)
	check("departure: all planned combat peers must leave", ops(1441803), "")
	host.arrive(1310733); queue.drain(player, PID, 7)
	check("departure: final peer releases one shot", ops(1441803), "UNITOPERATION_RANGE_ATTACK")
	fresh()
	host.units[1114118] = {id = 1114118, kind = "UNIT_SETTLER", x = 3, y = 26, moves = 2}
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: civilian beside a planned combat departure does not block it", held(), true)
	host.arrive(1310732); shotCan = true; queue.drain(player, PID, 7)
	check("departure: civilian may stay while the shot proceeds", ops(1441803), "UNITOPERATION_RANGE_ATTACK")

	fresh()
	applyOrders(player, PID, 7, {shot(), leave(), row(1441803, "FORTIFY")})
	host.arrive(1310732); shotCan = true
	queue.drain(player, PID, 7); queue.drain(player, PID, 7)
	check("departure: shooter's own follow-up order stays after its shot", ops(1441803),
		"UNITOPERATION_RANGE_ATTACK,UNITOPERATION_FORTIFY")

	fresh()
	applyOrders(player, PID, 7, {shot(), leave()})
	for _ = 1, 31 do queue.drain(player, PID, 7) end
	check("departure: a failed move cannot pin the queue past grace", queue.pendingCount(), 0)
	check("departure: stalled move never fires a still-declined shot", ops(1441803), "")
	check("departure: unresolved dependency is named", (lastEvent("orders_queue") or ""):find("queue_ranged_departure_not_clear", 1, true) ~= nil, true)

	fresh()
	applyOrders(player, PID, 7, {shot(), leave()})
	host.arrive(1310732) -- The host may still decline for LOS or another reason.
	queue.drain(player, PID, 7)
	check("departure: clearing overlap never bypasses native eligibility", ops(1441803), "")
	check("departure: a remaining host refusal is emitted normally", lastEvent("range_attack_refused") ~= nil, true)
	fresh(); applyOrders(player, PID, 7, {shot(), leave()})
	host.units[1310732].gone = true; shotCan = true; queue.drain(player, PID, 7)
	check("departure: a vanished peer no longer pins the shot", ops(1441803), "UNITOPERATION_RANGE_ATTACK")
	fresh(); applyOrders(player, PID, 7, {shot(), leave()})
	host.units[1441803].gone = true; queue.drain(player, PID, 7)
	check("departure: a vanished shooter is removed safely", queue.pending[1441803], nil)
	check("departure: a vanished shooter issues no operation", ops(1441803), "")
	fresh()
	applyOrders(player, PID, 7, {row(1441803, "MOVE_TO", 3, 27), shot(), leave()})
	check("departure: a shooter's own earlier move keeps its existing barrier", queue.pending[1441803].departure_wait, nil)
	fresh(); applyOrders(player, PID, 7, {shot(), leave()})
	host.arrive(1310732); shotCan = true; host.units[1441803].activity = "operation"
	queue.drain(player, PID, 7)
	check("departure: an intervening native operation must settle", ops(1441803), "")
	host.deactivate(1441803); queue.drain(player, PID, 7)
	check("departure: settled shooter resumes through ordinary eligibility", ops(1441803), "UNITOPERATION_RANGE_ATTACK")

	for _, verb in ipairs({"FORTIFY", "ATTACK", "SWAP"}) do
		fresh()
		applyOrders(player, PID, 7, {shot(), row(1310732, verb, 2, 25), leave()})
		check("departure: a peer's first " .. verb .. " is not a promised departure", held(), false)
	end
	fresh(); applyOrders(player, PID, 7, {shot()})
	check("departure: an unmentioned holder does not cause a wait", held(), false)
	fresh(); applyOrders(player, PID, 7, {shot(), row(1310732, "MOVE_TO", 3, 26)})
	check("departure: a move onto the origin is not a departure", held(), false)
	fresh(); applyOrders(player, PID, 7, {leave(), shot()})
	check("departure: earlier async move holds a still-declined shot", held(), true)
	check("departure: earlier move is requested while shot waits", ops(1310732), "UNITOPERATION_MOVE_TO")
	check("departure: shot does not fire before earlier move lands", ops(1441803), "")
	check("departure: no premature refusal on earlier move + shot", lastEvent("range_attack_refused"), nil)
	host.arrive(1310732); shotCan = true
	queue.drain(player, PID, 7)
	check("departure: earlier move arrival releases the waiting shot", ops(1441803), "UNITOPERATION_RANGE_ATTACK")
	check("departure: earlier move release is observed", lastEvent("queue_ranged_departure_released") ~= nil, true)
	fresh(); shotCan = true; applyOrders(player, PID, 7, {leave(), shot()})
	check("departure: legal shot after earlier move is not delayed", held(), false)
	check("departure: legal shot after earlier move fires immediately", ops(1441803), "UNITOPERATION_RANGE_ATTACK")
	fresh(); host.refuse[1310732] = { UNITOPERATION_MOVE_TO = true }; applyOrders(player, PID, 7, {leave(), shot()})
	check("departure: refused earlier move does not hold the shot", held(), false)
	fresh()
	host.units[1310733] = {id = 1310733, kind = "UNIT_WARRIOR", x = 3, y = 26, moves = 2}
	applyOrders(player, PID, 7, {leave(), shot(), row(1310733, "MOVE_TO", 4, 26)})
	check("departure: mixed earlier and later moves both hold the shot", held(), true)
	host.arrive(1310732); shotCan = true; queue.drain(player, PID, 7)
	check("departure: mixed wait still holds until later peer leaves too", ops(1441803), "")
	host.arrive(1310733); queue.drain(player, PID, 7)
	check("departure: mixed wait fires once both peers have left", ops(1441803), "UNITOPERATION_RANGE_ATTACK")
	fresh(); host.units[1310732].kind = "UNIT_SETTLER"
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: a civilian alone creates no combat dependency", held(), false)
	fresh(); host.units[1310732].kind = "UNIT_GALLEY"
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: a ship creates no land combat dependency", held(), false)
	fresh(); host.units[1310732].embarked = true
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: an embarked peer is not assumed to block a land shot", held(), false)
	fresh(); host.units[1441803].embarked = true
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: embarked shooters retain existing behavior", held(), false)
	fresh(); host.units[1310732].kind = "missing_definition"
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: unknown unit definitions do not create dependencies", held(), false)
	fresh(); shotCan = "throw"
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: a throwing eligibility query is not a known decline", held(), false)
	fresh(); shotCan = nil
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: missing eligibility is not a known decline", held(), false)
	fresh(); host.units[1441803].moves = 0
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: a spent shooter creates no dependency", held(), false)
	fresh(); host.units[1441803].attacks = 0
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: no remaining attack creates no dependency", held(), false)
	fresh(); host.units[1310732].moves = 0
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: a spent peer cannot promise departure", held(), false)
	fresh(); host.units[1441803].activity = "operation"
	applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: initially busy shooter retains existing behavior", held(), false)
	fresh(); applyOrders(player, PID, 7, {shot(), row(1310732, "MOVE_TO", 2.5, 25)})
	check("departure: an invalid destination creates no dependency", held(), false)

	local cfgForTest
	for i = 1, 60 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == nil then break end
		if name == "cfg" then cfgForTest = value; break end
	end
	assert(type(cfgForTest) == "table")
	local oldQueue = cfgForTest.OrderQueue; cfgForTest.OrderQueue = false
	fresh(); applyOrders(player, PID, 7, {shot(), leave()})
	check("departure: disabled order queue keeps existing behavior", held(), false)
	cfgForTest.OrderQueue = oldQueue
	ActivityTypes.ACTIVITY_AWAKE = oldAwake
	GameInfo.Units, UnitManager.CanStartOperation, Game.GetLocalPlayer = oldUnits, oldCan, oldLocal
end

-- single-20261224T140811Z-p1, turn 104. Knossos, Corinth, Argos and
-- Samos each had an aircraft at the moment the next one tried to land.
do
	local oldUnits, oldCan, oldLocal = GameInfo.Units, UnitManager.CanStartOperation, Game.GetLocalPlayer
	local rebase = "UNITOPERATION_REBASE"
	GameInfo.Units = {
		UNIT_BOMBER = { UnitType = "UNIT_BOMBER", Domain = "DOMAIN_AIR", FormationClass = "FORMATION_CLASS_AIR" },
		UNIT_FIGHTER = { UnitType = "UNIT_FIGHTER", Domain = "DOMAIN_AIR", FormationClass = "FORMATION_CLASS_AIR" },
	}
	Game.GetLocalPlayer = function() return PID end
	local spare, refuse
	UnitManager.CanStartOperation = function(unit, hash, unused, params)
		if hash ~= rebase then return oldCan(unit, hash, unused, params) end
		if refuse == unit:GetID() or not params then return false end
		if spare then return true end
		for _, other in pairs(host.units) do
			if other.x == params.x and other.y == params.y then return false end
		end
		return true
	end
	local function chain(count)
		reset()
		LOG, spare, refuse = {}, false, nil
		local bases = {{45,8}, {55,8}, {53,15}, {56,12}, {51,19}, {69,20}}
		local rows = {}
		for i = 1, count do
			host.units[i] = {id = i, kind = i == 2 and "UNIT_FIGHTER" or "UNIT_BOMBER",
				x = bases[i+1][1], y = bases[i+1][2], moves = 10}
			rows[i] = row(i, "REBASE", bases[i][1], bases[i][2])
		end
		return rows
	end
	local function drain()
		queue.drain(player, PID, 7)
	end
	local rows = chain(5)
	applyOrders(player, PID, 7, rows)
	check("rebase: only the lead aircraft goes first", #host.ops, 1)
	check("rebase: occupied runways hold the other four", queue.count, 4)
	check("rebase: the wait names its order", field(lastEvent("queue_move_departure_wait"), "verb"), "REBASE")
	check("rebase: no premature refusal", lastEvent("order_refused"), nil)
	for i = 1, 5 do
		drain()
		check("rebase: request once in departure order " .. i, ops(i), rebase)
		check("rebase: wait for actual departure " .. i, #host.ops, i)
		host.arrive(i)
		check("rebase: same target " .. i, host.units[i].x == rows[i].x and host.units[i].y == rows[i].y, true)
		drain()
	end
	check("rebase: no pending work", queue.pendingCount(), 0)

	rows = chain(2)
	spare = true
	applyOrders(player, PID, 7, rows)
	check("rebase: a free slot is used immediately", #host.ops, 2)
	check("rebase: free slot does not wait", queue.count, 0)
	rows = chain(2)
	refuse = 1
	applyOrders(player, PID, 7, rows)
	check("rebase: no wait for a refused departure", queue.pendingCount(), 0)
	check("rebase: cannot use a full base", #host.ops, 0)
	rows = chain(2)
	applyOrders(player, PID, 7, {rows[2]})
	check("rebase: a stationary plane keeps the refusal", field(lastEvent("order_refused"), "why"), "cannot_rebase")
	check("rebase: a stationary plane cannot cause a wait", queue.pendingCount(), 0)
	rows = chain(2)
	applyOrders(player, PID, 7, {rows[2], rows[1]})
	check("rebase: a future departure cannot cause a wait", queue.count, 0)
	rows = chain(2)
	rows[1].x, rows[1].y = host.units[2].x, host.units[2].y
	applyOrders(player, PID, 7, rows)
	check("rebase: reciprocal flights cannot start a cycle", queue.pendingCount(), 0)
	rows = chain(3)
	rows[3].x, rows[3].y = rows[2].x, rows[2].y
	applyOrders(player, PID, 7, rows)
	check("rebase: only one plane can claim the last slot", queue.count, 1)
	host.arrive(1)
	drain()
	check("rebase: the first follower takes the slot", ops(2), rebase)
	check("rebase: no second arrival", ops(3), "")
	rows = chain(2)
	applyOrders(player, PID, 7, rows)
	refuse = 2
	host.arrive(1)
	drain()
	check("rebase: legality is checked again after the departure", ops(2), "")
	check("rebase: a later refusal closes the wait", queue.pendingCount(), 0)
	rows = chain(3)
	applyOrders(player, PID, 7, rows)
	for _ = 1, 30 do drain() end
	check("rebase: no one lands on a stuck leader", #host.ops, 1)
	check("rebase: a stalled chain times out", queue.pendingCount(), 0)
	GameInfo.Units, UnitManager.CanStartOperation, Game.GetLocalPlayer = oldUnits, oldCan, oldLocal
end

-- 10d. A unit ordered onto a plot its own column is leaving waits for the plot.
-- The host cannot path a unit onto a plot one of its own formation class
-- holds, so the follower of a column was refused `move_no_path` and stood
-- still while the unit ahead left: 9, 15, 1 and 26 unit-turns in four games of
-- 2026-11-15. The fake host answers the path the way the live one does: one
-- plot when a unit of ours of the same class stands on the destination.
do
	local oldUnits, oldLocal = GameInfo.Units, Game.GetLocalPlayer
	queue.pending = {}
	GameInfo.Units = {
		UNIT_ARCHER = {UnitType = "UNIT_ARCHER", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 15, RangedCombat = 25},
		UNIT_WARRIOR = {UnitType = "UNIT_WARRIOR", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 20, RangedCombat = 0},
		UNIT_SETTLER = {UnitType = "UNIT_SETTLER", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_CIVILIAN", Combat = 0, RangedCombat = 0},
		UNIT_TRADER = {UnitType = "UNIT_TRADER", FormationClass = "FORMATION_CLASS_CIVILIAN"},
		UNIT_GURU = {UnitType = "UNIT_GURU", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 90},
		UNIT_APOSTLE = {UnitType = "UNIT_APOSTLE", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 110},
	}
	Game.GetLocalPlayer = function() return PID end
	Map.GetPlotIndex = function(x, y) return y * 100 + x end
	UnitManager.GetMoveToPathEx = function(unit, destination)
		local mine = GameInfo.Units[unit.GetUnitType()]
		for _, other in pairs(host.units) do
			if not other.gone and other.id ~= unit.GetID() and other.y * 100 + other.x == destination
					and not (unit.GetUnitType() == "UNIT_GURU" and other.kind == "UNIT_TRADER")
					and GameInfo.Units[other.kind].FormationClass == mine.FormationClass then
				return { plots = { 1 }, turns = { 0 } }
			end
		end
		return { plots = { 1, destination }, turns = { 0, 1 } }
	end
	local AHEAD, BEHIND = 1310733, 1441804
	local function column(followerKind)
		reset(); LOG = {}
		host.units[AHEAD] = {id = AHEAD, kind = "UNIT_WARRIOR", x = 5, y = 5, moves = 2}
		host.units[BEHIND] = {id = BEHIND, kind = followerKind or "UNIT_ARCHER", x = 4, y = 5, moves = 2}
	end
	local follow = function() return row(BEHIND, "MOVE_TO", 5, 5) end
	local lead = function() return row(AHEAD, "MOVE_TO", 6, 5) end
	local waited = function() return lastEvent("queue_move_departure_wait") ~= nil end

	-- On turn 4 at (56,34), the AT Crew joining a Corps still blocked a
	-- third AT Crew's path until the host removed the partner.
	do
		local config
		for i = 1, 60 do
			local name, value = debug.getupvalue(applyOrders, i)
			if name == "cfg" then config = value; break end
		end
		local oldCan, oldTypes = UnitManager.CanStartCommand, UnitCommandTypes
		local oldDecides, oldTurn = rawget(config, "CivvisDecides"), Game.GetCurrentGameTurn
		local actor, allow = 1048581, true
		UnitCommandTypes = { PARAM_UNIT_PLAYER = "player", PARAM_UNIT_ID = "unit" }
		UnitManager.CanStartCommand = function(_, _, args) return allow and args.player == PID end
		Game.GetCurrentGameTurn = function() return 7 end
		rawset(config, "CivvisDecides", true)
		withRivalTurn(config, function(mode)
			local function combine(verb, denied, reverse)
				column("UNIT_WARRIOR")
				frames.reset()
				host.units[actor] = {id = actor, kind = "UNIT_WARRIOR", x = 5, y = 6, moves = 2}
				allow = not denied
				local join = reverse and row(AHEAD, verb, PID, actor) or row(actor, verb, PID, AHEAD)
				applyOrders(player, PID, 7, {join, follow()})
			end
			for _, verb in ipairs({"FORM_CORPS", "FORM_ARMY"}) do
				combine(verb)
				check(mode .. " requested " .. verb, #host.commands, 1)
				check(mode .. " waits on " .. verb, waited(), true)
				queue.drain(player, PID, 7)
				check("no move while occupied", ops(BEHIND), "")
				host.units[AHEAD].gone = true
				queue.drain(player, PID, 7)
				check("walk after removal", ops(BEHIND), "UNITOPERATION_MOVE_TO")
				check("combine sent just once", #host.commands, 1)
			end
			combine("FORM_CORPS", true)
			check("a refused combine cannot release the tile", waited(), false)
			combine("FORM_CORPS", false, true)
			check("the surviving actor keeps its tile", waited(), false)
			column()
			frames.reset()
			frames.noteFormation(PID, 6, actor, AHEAD, 1)
			frames.noteFormation(PID + 1, 7, actor, AHEAD, 2)
			applyOrders(player, PID, 7, {follow()})
			check("a different turn or seat cannot free this tile", waited(), false)
			combine("FORM_CORPS")
			for i = 1, 6 do queue.drain(player, PID, 7) end
			check("a missing removal is bounded", queue.pending[BEHIND], nil)
			check("the blocked walk was never sent", ops(BEHIND), "")
		end)
		frames.reset()
		rawset(config, "CivvisDecides", oldDecides)
		UnitManager.CanStartCommand, UnitCommandTypes = oldCan, oldTypes
		Game.GetCurrentGameTurn = oldTurn
	end

	-- On turns 181 and 182 a Trader stayed at (43,29) throughout both
	-- departures. The Guru gets a path as soon as the religious unit leaves.
	for _, kind in ipairs({"UNIT_APOSTLE", "UNIT_GURU"}) do
		column("UNIT_GURU")
		host.units[AHEAD].kind = kind
		host.units[6881309] = {id = 6881309, kind = "UNIT_TRADER", x = 5, y = 5, moves = 2}
		applyOrders(player, PID, 7, {lead(), follow()})
		check("religious column: waits for " .. kind, waited(), true)
		queue.drain(player, PID, 7)
		check("religious column: no walk before the departure", ops(BEHIND), "")
		host.arrive(AHEAD)
		queue.drain(player, PID, 7)
		check("religious column: the Trader can stay", ops(BEHIND), "UNITOPERATION_MOVE_TO")
		check("religious column: never moves the Trader", ops(6881309):find("MOVE_TO", 1, true), nil)
	end

	column("UNIT_GURU")
	host.units[AHEAD].kind = "UNIT_APOSTLE"
	applyOrders(player, PID, 7, {follow()})
	check("religious column: no wait for a stationary Apostle", waited(), false)
	check("religious column: the path still blocks the Guru", ops(BEHIND), "")

	-- T89: an Apostle at 64 HP was still waiting for a departure
	-- when the Guru tried to heal it. The Apostle arrived that frame.
	do
		column("UNIT_APOSTLE")
		host.units[AHEAD].kind = "UNIT_APOSTLE"
		host.units[BEHIND].faith, host.units[BEHIND].damage = 3, 36
		host.units[42] = {id = 42, kind = "UNIT_GURU", x = 6, y = 6, moves = 4, heals = 2, faith = 3}
		host.refuse[42] = {UNITOPERATION_RELIGIOUS_HEAL = true}
		applyOrders(player, PID, 7, {lead(), follow(), row(42, "RELIGIOUS_HEAL")})
		check("the Apostle has to wait", waited(), true)
		check("the Guru sees the queued patient", queue.pending[42] ~= nil, true)
		queue.drain(player, PID, 7)
		host.arrive(AHEAD)
		queue.drain(player, PID, 7)
		check("the patient is walking", ops(BEHIND), "UNITOPERATION_MOVE_TO")
		check("the Guru still waits for arrival", queue.pending[42] ~= nil, true)
		host.arrive(BEHIND)
		host.refuse[42] = nil
		queue.drain(player, PID, 7)
		queue.drain(player, PID, 7)
		check("heal the arriving Apostle once", ops(42), "UNITOPERATION_RELIGIOUS_HEAL")
	end

	-- In Single Player the whole column is asked to walk at once: Civ VI carries out one
	-- request after the other. What the interface shows comes later.
	do
		local config
		for i = 1, 60 do
			local name, value = debug.getupvalue(applyOrders, i)
			if name == "cfg" then config = value; break end
		end
		local LAST = 1507340
		withRivalTurn(config, function(mode)
			local early, done = mode == "built-in", false
			if early then CivvisSolo.allDone = function() return done end end
			local function start(...)
				done = false
				column()
				host.units[LAST] = {id = LAST, kind = "UNIT_ARCHER", x = 3, y = 5, moves = 2}
				applyOrders(player, PID, 7, {...})
				queue.drain(player, PID, 7)
			end
			local last = function() return row(LAST, "MOVE_TO", 4, 5) end
			local walk = early and "UNITOPERATION_MOVE_TO" or ""
			-- The orders may name the last one first.
			start(last(), follow(), row(BEHIND, "FORTIFY"), lead())
			check(mode .. " the second walks at once", ops(BEHIND), walk)
			check(mode .. " and so does the third", ops(LAST), walk)
			if early then
				local order = {}
				for _, op in ipairs(host.ops) do order[#order + 1] = op.id end
				check("in the order of the column", table.concat(order, ","), AHEAD .. "," .. BEHIND .. "," .. LAST)
				check("to the plots that are left", host.units[BEHIND].pendingX .. "," .. host.units[LAST].pendingX, "5,4")
				-- The one ahead is shown to have left, the others not yet.
				host.arrive(AHEAD); queue.drain(player, PID, 7)
				check("nothing is asked twice", ops(BEHIND) .. ops(LAST), walk .. walk)
				check("both are still awaited", queue.pending[BEHIND] ~= nil and queue.pending[LAST] ~= nil, true)
				-- They arrive with no movement left. What follows still goes out.
				host.units[BEHIND].moves, host.units[LAST].moves = 1, 1
				host.arrive(BEHIND); host.arrive(LAST)
				for _ = 1, 3 do queue.drain(player, PID, 7) end
				check("the second fortifies where it arrived", ops(BEHIND), "UNITOPERATION_MOVE_TO,UNITOPERATION_FORTIFY")
				check("and the queue is empty", queue.pendingCount() + queue.watching, 0)
				check("with no refusal", queue.stats.refused, 0)

				-- What follows is checked on the next pass, as behind every walk. Civ VI can
				-- still show the walk as under way: then it is ended first.
				start(lead(), follow(), row(BEHIND, "RANGE_ATTACK", 7, 5))
				host.units[BEHIND].activity, host.allow_cancel = "operation", true
				host.arrive(AHEAD); host.arrive(BEHIND)
				check("its landing wakes only its own unit's orders", queue.noteUnitEvent(PID, PID, BEHIND), true)
				queue.drain(player, PID, 7)
				check("no shot while the walk was only just seen to land", ops(BEHIND), walk)
				queue.drain(player, PID, 7)
				check("the walk is ended first", #host.commands > 0 and host.commands[#host.commands].id, BEHIND)
				check("then it shoots", ops(BEHIND), walk .. ",UNITOPERATION_RANGE_ATTACK")
				host.allow_cancel = false

				-- With nothing behind it, a landing is no reason to run the whole queue.
				start(lead(), follow())
				host.arrive(AHEAD); host.arrive(BEHIND)
				check("a landing with nothing behind it wakes nobody", queue.noteUnitEvent(PID, PID, BEHIND), false)
				queue.drain(player, PID, 7)
				check("and is done on the next pass", queue.pending[BEHIND], nil)

				-- More than it can walk this turn: that is cut to its reach, so it waits.
				column(); host.units[BEHIND].x = 3
				applyOrders(player, PID, 7, {lead(), follow()})
				check("two plots with two moves left are asked for at once", ops(BEHIND), walk)
				column(); host.units[BEHIND].x = 2
				applyOrders(player, PID, 7, {lead(), follow()})
				check("three are not", ops(BEHIND), "")

				-- It ran out of movement on the way. The map can be behind, so that says
				-- nothing until all is done. Then nobody waits for the rest of it.
				start(lead(), follow())
				host.arrive(AHEAD); host.units[BEHIND].moves = 0
				for _ = 1, 4 do queue.drain(player, PID, 7) end
				check("a unit shown without movement can still arrive", queue.pending[BEHIND] ~= nil, true)
				done = true
				for _ = 1, 2 do queue.drain(player, PID, 7) end
				check("but not once all is done", queue.pending[BEHIND], nil)
				check("nor is it asked again", ops(BEHIND), walk)

				-- The one ahead leaves its formation first, so its walk is in the queue.
				local can = UnitManager.CanStartCommand
				UnitManager.CanStartCommand = function() return true end
				start(row(AHEAD, "EXIT_FORMATION"), lead(), follow())
				check("the one ahead walks when its turn comes", ops(AHEAD), walk)
				check("and the second right behind it", ops(BEHIND), walk)
				queue.drain(player, PID, 7)
				check("once", ops(BEHIND), walk)
				UnitManager.CanStartCommand = can

				-- The second of three was not taken up. The third waits for it once more.
				start(lead(), follow(), last(), row(LAST, "RANGE_ATTACK", 7, 5))
				host.units[BEHIND].pendingX, host.units[LAST].pendingX = nil, nil
				host.arrive(AHEAD); done = true
				for _ = 1, 2 do queue.drain(player, PID, 7) end
				check("the second is asked again", ops(BEHIND), walk .. "," .. walk)
				check("the third is still there", queue.pending[LAST] ~= nil, true)
				done = false; host.arrive(BEHIND)
				queue.drain(player, PID, 7)
				check("and walks behind it", ops(LAST), walk .. "," .. walk)
				host.arrive(LAST)
				for _ = 1, 2 do queue.drain(player, PID, 7) end
				check("to shoot from there", ops(LAST), walk .. "," .. walk .. ",UNITOPERATION_RANGE_ATTACK")

				-- A walk that Civ VI did not take up is asked for again once all is done.
				start(lead(), follow())
				host.units[BEHIND].pendingX = nil
				host.arrive(AHEAD); queue.drain(player, PID, 7)
				check("it gets time to show", ops(BEHIND), walk)
				done = true
				for _ = 1, 2 do queue.drain(player, PID, 7) end
				check("then it is asked again", ops(BEHIND), walk .. "," .. walk)
				host.arrive(BEHIND); queue.drain(player, PID, 7)
				check("and lands", queue.pendingCount() + queue.watching, 0)

				-- The one ahead did not leave: nobody waits for it once all is done.
				start(lead(), follow())
				done = true
				for _ = 1, 3 do queue.drain(player, PID, 7) end
				check("a plot that stays taken ends the wait", queue.pending[BEHIND], nil)
				check("by its name", queue.stats.refusals.queue_move_departure_not_clear, 1)
				check("with one request in all", ops(BEHIND), walk)
			end
			-- Nor does a walk go out at once that would start a war.
			if early then
				local ledger
				for i = 1, 60 do
					local name, value = debug.getupvalue(queue.followAtOnce, i)
					if name == "CivvisLedger" then ledger = value end
				end
				ledger = ledger or CivvisLedger
				local asks = ledger.warStarters
				ledger.warStarters = function(_, x) return x == 5 and { 4 } or nil end
				start(lead(), follow())
				check("a walk that starts a war is not asked for", ops(BEHIND), "")
				check("the one ahead walks", ops(AHEAD), walk)
				ledger.warStarters = asks
			end
			-- Nobody walks onto a plot that no accepted walk leaves.
			host.refuse[AHEAD] = nil
			column(); host.refuse[AHEAD] = { UNITOPERATION_MOVE_TO = true }
			applyOrders(player, PID, 7, {lead(), follow()})
			check(mode .. " no walk behind one that was refused", ops(BEHIND), "")
			host.refuse[AHEAD] = nil
		end)
	end

	-- A plot opening up does not clear a safety refusal. Feed the flags
	-- set by the board checks to the same column as the positive case.
	for _, reason in ipairs({"builder_barbarian_guard_hold", "builder_barbarian_capture_hold",
			"settler_scout_guard_hold", "settler_scout_hold", "active_fire_civilian_hold"}) do
		column()
		local held = follow()
		held["_civvis_" .. reason] = true
		applyOrders(player, PID, 7, {held, lead()})
		host.arrive(AHEAD)
		queue.drain(player, PID, 7)
		check(reason .. ": held follower stays", ops(BEHIND), "")
		check(reason .. ": no departure wait", waited(), false)
		check(reason .. ": leader still moves", ops(AHEAD), "UNITOPERATION_MOVE_TO")
		local refusal = reason == "settler_scout_hold" and "settler_scout_capture_hold" or reason
		check(reason .. ": refusal counted", (lastEvent("orders") or ""):find('"' .. refusal .. '":1', 1, true) ~= nil, true)
	end

	-- Cuenca, T62 in the isolated Solo siege. A wounded Man-at-Arms
	-- takes the ram away. Its healthy replacement needs the tile it holds.
	do
		local start = UnitManager.CanStartCommand
		local ok, RAM = true, 2490371
		GameInfo.Units.UNIT_BATTERING_RAM = {UnitType = "UNIT_BATTERING_RAM",
			Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_SUPPORT", Combat = 0}
		UnitCommandTypes.PARAM_UNIT_PLAYER, UnitCommandTypes.PARAM_UNIT_ID = "player", "unit"
		UnitManager.CanStartCommand = function(unit, hash)
			if hash == "UNITCOMMAND_ENTER_FORMATION" or hash == "UNITCOMMAND_EXIT_FORMATION" then return ok end
			return start(unit, hash)
		end
		local function escort(verb)
			column("UNIT_WARRIOR")
			host.units[RAM] = {id = RAM, kind = "UNIT_BATTERING_RAM", x = 5, y = 5, moves = 2}
			return row(AHEAD, verb, PID, RAM)
		end
		for _, verb in ipairs({"ENTER_FORMATION", "EXIT_FORMATION"}) do
			local first = escort(verb)
			applyOrders(player, PID, 7, {first, lead(), follow()})
			check("relief: accepted " .. verb, host.commands[1] and host.commands[1].command, "UNITCOMMAND_" .. verb)
			check("relief: the leader's queued walk holds the follower", waited(), true)
			queue.drain(player, PID, 7)
			check("relief: the escort walks first", ops(AHEAD), "UNITOPERATION_MOVE_TO")
			check("relief: the tile is still occupied", ops(BEHIND), "")
			host.arrive(AHEAD)
			queue.drain(player, PID, 7)
			check("relief: the follower now enters", ops(BEHIND), "UNITOPERATION_MOVE_TO")
			check("relief: waiting ends on observed departure", lastEvent("queue_move_departure_released") ~= nil, true)
		end
		-- The owner can still have no route on the first callback after the
		-- formation. There is no host operation to repeat at this point.
		local path = UnitManager.GetMoveToPathEx
		local blocked = true
		UnitManager.GetMoveToPathEx = function(unit, target)
			if blocked and unit.GetID() == AHEAD then return { plots = { 1 }, turns = { 0 } } end
			return path(unit, target)
		end
		local forming = escort("ENTER_FORMATION")
		applyOrders(player, PID, 7, {forming, lead(), follow()})
		queue.drain(player, PID, 7)
		check("relief: keep both walks through a transient no path", queue.pendingCount(), 2)
		check("relief: a blocked path sends nothing", ops(AHEAD), "")
		blocked = false
		queue.drain(player, PID, 7)
		check("relief: after forming send the first walk once", ops(AHEAD), "UNITOPERATION_MOVE_TO")
		host.arrive(AHEAD)
		queue.drain(player, PID, 7)
		check("relief: replacement after the delayed walk", ops(BEHIND), "UNITOPERATION_MOVE_TO")
		blocked = true
		forming = escort("ENTER_FORMATION")
		applyOrders(player, PID, 7, {forming, lead(), follow()})
		for _ = 1, 3 do queue.drain(player, PID, 7) end
		check("relief: a real block ends the wait", queue.pendingCount(), 0)
		check("relief: do not send an impossible route", ops(AHEAD), "")
		check("relief: no follower through the blocked formation", ops(BEHIND), "")
		check("relief: name the blocked leader once", queue.stats.refusals.move_no_path, 1)
		-- On a new Information Era start, our Settler left a guard and
		-- sought (18,24) while the guard was passing through that tile.
		-- Nobody was following the Settler out of its old tile.
		local function part(kind, paced)
			column()
			host.units[AHEAD].kind = kind
			local leave = row(AHEAD, "EXIT_FORMATION")
			if paced then
				queue.reset(7)
				queue.push(AHEAD, leave)
				queue.push(AHEAD, lead())
				queue.pending[AHEAD].paced_first = true
				queue.drain(player, PID, 7)
			else
				applyOrders(player, PID, 7, {leave, lead()})
			end
		end
		for _, paced in ipairs({false, true}) do
			blocked = true
			part("UNIT_SETTLER", paced)
			queue.drain(player, PID, 7)
			if paced then queue.drain(player, PID, 7) end
			check("unlinked Settler keeps its walk", queue.pendingCount(), 1)
			check("a path probe issues no operation", ops(AHEAD), "")
			check("no premature refusal", queue.stats.refused, 0)
			blocked = false
			queue.drain(player, PID, 7)
			check("unlinked Settler walks once as soon as possible", ops(AHEAD), "UNITOPERATION_MOVE_TO")
			host.arrive(AHEAD)
			queue.drain(player, PID, 7)
			check("unlinked walk settles", queue.pendingCount(), 0)
		end
		part("UNIT_SETTLER")
		queue.drain(player, PID, 7)
		check("an open route needs no delay", ops(AHEAD), "UNITOPERATION_MOVE_TO")
		blocked = true
		part("UNIT_SETTLER")
		for _ = 1, 3 do queue.drain(player, PID, 7) end
		check("unlinked Settler does not stall a blocked turn", queue.pendingCount(), 0)
		check("unlinked Settler reports the block once", queue.stats.refusals.move_no_path, 1)
		part("UNIT_WARRIOR")
		queue.drain(player, PID, 7)
		check("other unlinks still finish on the first callback", queue.stats.refusals.move_no_path, 1)
		-- A fast escort leaves a slow Settler. While the game still shows the
		-- pair, its path has the pair's reach.
		local byIndex = Map.GetPlotByIndex
		Map.GetPlotByIndex = function() return { GetX = function() return 6 end, GetY = function() return 5 end } end
		for _, lasts in ipairs({1, 9}) do
			local calls = 0
			UnitManager.GetMoveToPathEx = function(unit, target)
				if unit.GetID() ~= AHEAD then return path(unit, target) end
				calls = calls + 1
				return { plots = { 1, 2, target }, turns = { 0, 1, calls > lasts and 1 or 2 } }
			end
			column()
			applyOrders(player, PID, 7, {row(AHEAD, "EXIT_FORMATION"), row(AHEAD, "MOVE_TO", 8, 5)})
			queue.drain(player, PID, 7)
			check("the pair's reach does not cut the walk of the one who left", ops(AHEAD), "")
			for _ = 1, 2 do queue.drain(player, PID, 7) end
			check("its walk goes out", ops(AHEAD), "UNITOPERATION_MOVE_TO")
			check("whole once the pair is gone, and as far as it gets if the reach is its own", host.units[AHEAD].pendingX, lasts == 1 and 8 or 6)
		end
		Map.GetPlotByIndex = byIndex
		UnitManager.GetMoveToPathEx = path
		-- The same handoff is common after a settler unlinks from its guard.
		GameInfo.Units.UNIT_BUILDER = {UnitType = "UNIT_BUILDER", Domain = "DOMAIN_LAND",
			FormationClass = "FORMATION_CLASS_CIVILIAN", Combat = 0, RangedCombat = 0}
		column("UNIT_BUILDER")
		host.units[AHEAD].kind = "UNIT_SETTLER"
		applyOrders(player, PID, 7, {row(AHEAD, "EXIT_FORMATION"), lead(), follow()})
		check("relief: the builder waits for the settler", waited(), true)
		queue.drain(player, PID, 7)
		check("relief: no walk before the settler moves", ops(BEHIND), "")
		host.arrive(AHEAD)
		queue.drain(player, PID, 7)
		check("relief: the builder follows", ops(BEHIND), "UNITOPERATION_MOVE_TO")
		GameInfo.Units.UNIT_BUILDER = nil
		local hold = escort("ENTER_FORMATION")
		local held = follow()
		held._civvis_active_fire_civilian_hold = true
		applyOrders(player, PID, 7, {hold, lead(), held})
		check("relief: preserve an existing safety hold", waited(), false)
		local first = escort("ENTER_FORMATION")
		applyOrders(player, PID, 7, {first, follow(), lead()})
		check("relief: a later plan is not a queued departure", waited(), false)
		first = escort("ENTER_FORMATION")
		applyOrders(player, PID, 7, {first, row(AHEAD, "MOVE_TO", 4, 5), follow()})
		check("relief: no wait for a swap", waited(), false)
		first = escort("ENTER_FORMATION")
		applyOrders(player, PID, 7, {first, row(AHEAD, "FORTIFY"), lead(), follow()})
		check("relief: no wait through another command", waited(), false)
		ok = false
		first = escort("ENTER_FORMATION")
		applyOrders(player, PID, 7, {first, lead(), follow()})
		check("relief: failed formation cannot hold the follower", waited(), false)
		UnitManager.CanStartCommand = start
		UnitCommandTypes.PARAM_UNIT_PLAYER, UnitCommandTypes.PARAM_UNIT_ID = nil, nil
		GameInfo.Units.UNIT_BATTERING_RAM = nil
	end

	-- The follower's row comes first, as the decider usually sends it.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	check("column: the follower is queued, not refused", waited(), true)
	check("column: nothing is asked of the host for it yet", ops(BEHIND), "")
	check("column: no refusal is counted", (lastEvent("orders") or ""):find("move_no_path", 1, true), nil)
	check("column: the unit ahead is ordered as planned", ops(AHEAD), "UNITOPERATION_MOVE_TO")
	queue.drain(player, PID, 7)
	check("column: the follower waits while the plot is held", ops(BEHIND), "")
	host.arrive(AHEAD)
	queue.drain(player, PID, 7)
	check("column: the follower moves once the plot is clear", ops(BEHIND), "UNITOPERATION_MOVE_TO")
	check("column: the release is on the log", lastEvent("queue_move_departure_released") ~= nil, true)
	-- The move just issued is watched until it lands, like a first order's
	-- walk: with nothing left in the queue the replan frame was exported
	-- with the follower still on the plot it was leaving (36, 40 and 61
	-- units a game on civvis-20261115T120431Z, 113645Z and 101703Z).
	check("column: the follower's walk holds the frame until it lands", queue.pendingCount(), 1)
	check("column: as a watch, with nothing more to issue", #queue.pending[BEHIND].rows, 0)
	queue.drain(player, PID, 7)
	check("column: still held while it has not landed", queue.pendingCount(), 1)
	host.arrive(BEHIND)
	queue.drain(player, PID, 7)
	check("column: the queue drains", queue.pendingCount(), 0)
	check("column: and nothing more was asked of the host", ops(BEHIND), "UNITOPERATION_MOVE_TO")

	-- The same with the unit ahead named first in the batch.
	column()
	applyOrders(player, PID, 7, {lead(), follow()})
	check("column, leader first: the follower still waits", waited(), true)
	host.arrive(AHEAD)
	queue.drain(player, PID, 7)
	check("column, leader first: and moves once clear", ops(BEHIND), "UNITOPERATION_MOVE_TO")

	-- A follow-up behind the follower's walk keeps its place.
	column()
	applyOrders(player, PID, 7, {follow(), row(BEHIND, "FORTIFY"), lead()})
	host.arrive(AHEAD)
	queue.drain(player, PID, 7)
	check("column: the follower's own follow-up waits for its walk", ops(BEHIND), "UNITOPERATION_MOVE_TO")
	check("column: …and is still queued", queue.pendingCount(), 1)
	host.arrive(BEHIND)
	queue.drain(player, PID, 7)
	queue.drain(player, PID, 7)
	check("column: …and runs once the walk lands", ops(BEHIND), "UNITOPERATION_MOVE_TO,UNITOPERATION_FORTIFY")

	-- A unit that is not leaving is not waited for: refused at once, as before.
	column()
	applyOrders(player, PID, 7, {follow()})
	check("held plot: no wait for a unit with no order", waited(), false)
	check("held plot: refused by the host's own answer", (lastEvent("orders") or ""):find("move_no_path", 1, true) ~= nil, true)
	column()
	applyOrders(player, PID, 7, {follow(), row(AHEAD, "FORTIFY")})
	check("held plot: no wait for a unit told to stay", waited(), false)

	-- Two units trading plots is the decider's SWAP; waiting on each other only spends the wait.
	column()
	applyOrders(player, PID, 7, {follow(), row(AHEAD, "MOVE_TO", 4, 5)})
	check("trade: units ordered onto each other's plots do not wait", waited(), false)

	-- T9 Suleiman t49 as recorded: both opening moves were refused. Both
	-- have another MOVE_TO after their reciprocal first step. Mock native
	-- legality rather than inferring that the real host would allow a swap.
	do
		local config;
		for i = 1, 100 do
			local name, value = debug.getupvalue(queue.reciprocalFirsts, i)
			if name == "cfg" then config = value; break end
		end
		assert(config ~= nil, "order queue fixture must reach the agent config")
		local profile = {
			CivvisDecides = true, Difficulty = "DIFFICULTY_DEITY", MapScript = "Pangaea.lua",
			MapSize = "MAPSIZE_DUEL", GameSpeed = "GAMESPEED_ONLINE", RunTag = "civvis-t9-20261203T201204Z",
			OrderQueueGraceTicks = 3,
		}
		local saved = {}
		for k, v in pairs(profile) do saved[k] = { config[k] }; config[k] = v end
		local oldVictory, oldMajors = Game.IsVictoryEnabled, PlayerManager.GetAliveMajorIDs
		local oldRival = rawget(Players, 1)
		Players[1] = { GetScore = function() return 0 end }
		local victories = { VICTORY_CONQUEST = true, VICTORY_SCORE = true }
		Game.IsVictoryEnabled = function(tag) return victories[tag] == true end
		PlayerManager.GetAliveMajorIDs = function() return { PID, 1 } end
		local WARRIOR, ARCHER = 786437, 393220
		local function witness()
			reset(); LOG = {}
			host.units[WARRIOR] = { id = WARRIOR, kind = "UNIT_WARRIOR", x = 22, y = 21, moves = 2 }
			host.units[ARCHER] = { id = ARCHER, kind = "UNIT_ARCHER", x = 22, y = 20, moves = 2 }
		end
		local function exchange()
			return { row(WARRIOR, "MOVE_TO", 22, 20), row(WARRIOR, "MOVE_TO", 21, 19),
				row(ARCHER, "MOVE_TO", 22, 21), row(ARCHER, "MOVE_TO", 22, 22) }
		end
		local SWAP, MOVE = "UNITOPERATION_SWAP_UNITS", "UNITOPERATION_MOVE_TO"

		witness()
		local SHOOTER = 1441809
		host.units[SHOOTER] = { id = SHOOTER, kind = "UNIT_ARCHER", x = 22, y = 21, moves = 2, activity = "awake" }
		local oldSwapCan = UnitManager.CanStartOperation
		UnitManager.CanStartOperation = function(unit, hash, ...)
			if unit and unit:GetID() == SHOOTER and hash == "UNITOPERATION_RANGE_ATTACK" then return false end
			return oldSwapCan(unit, hash, ...)
		end
		local swapRows = exchange()
		swapRows[#swapRows + 1] = row(SHOOTER, "RANGE_ATTACK", 21, 21)
		applyOrders(player, PID, 49, swapRows)
		UnitManager.CanStartOperation = oldSwapCan
		check("T9 exchange: earlier reciprocal swap refills the plot so co-located shot does not wait",
			lastEvent("queue_ranged_departure_wait"), nil)

		witness()
		applyOrders(player, PID, 49, exchange())
		check("T9 exchange requests one native swap, not two walks", ops(), SWAP)
		check("T9 exchange asks for the partner's current plot", host.ops[1] and host.ops[1].y, 20)
		check("T9 exchange retains both follow-ups", queue.pendingCount(), 2)
		check("T9 exchange distinguishes requested from settled", lastEvent("queue_reciprocal_swap_landed"), nil)
		queue.noteUnitEvent(PID, PID, WARRIOR)
		host.units[WARRIOR].y = 20
		queue.drain(player, PID, 49)
		check("T9 exchange holds both tails while only one position has landed", ops(), SWAP)
		host.units[ARCHER].y = 21
		queue.drain(player, PID, 49)
		check("T9 exchange warrior keeps its retreat leg", ops(WARRIOR), SWAP .. "," .. MOVE)
		check("T9 exchange archer keeps its advance leg", ops(ARCHER), MOVE)
		check("T9 exchange emits a bilateral landing receipt", lastEvent("queue_reciprocal_swap_landed") ~= nil, true)
		check("T9 exchange warrior retreat is still aimed at the recorded tile",
			host.units[WARRIOR].pendingX, 21)
		check("T9 exchange archer advance is still aimed at the recorded tile",
			host.units[ARCHER].pendingY, 22)
		host.arrive(WARRIOR); host.arrive(ARCHER)
		queue.drain(player, PID, 49)
		check("T9 exchange later walks complete in the ordinary queue", queue.pendingCount(), 0)

		for _, index in ipairs({1, 3}) do
			witness()
			local pair = exchange()
			pair[index]._civvis_settler_barbarian_combat_hold = true
			applyOrders(player, PID, 49, pair)
			check("held side prevents swap " .. index, lastEvent("queue_reciprocal_swap_sent"), nil)
			check("held side prevents swap tails " .. index, queue.pendingCount(), 0)
		end

		witness()
		host.refuse[WARRIOR] = { [SWAP] = true }
		applyOrders(player, PID, 49, exchange())
		check("native swap refusal preserves stock blocked-leg behavior", ops(), "")
		check("native swap refusal does not fabricate a request receipt", lastEvent("queue_reciprocal_swap_sent"), nil)
		check("native swap refusal does not leave either bad tail queued", queue.pendingCount(), 0)
		check("native swap refusal still reports the stock path refusal",
			(lastEvent("orders") or ""):find("move_no_path", 1, true) ~= nil, true)

		witness()
		applyOrders(player, PID, 49, exchange())
		host.units[WARRIOR].y = 20
		for _ = 1, 3 do queue.drain(player, PID, 49) end
		check("one-sided exchange is bounded by the existing grace", queue.pendingCount(), 0)
		check("one-sided exchange sends no follow-up", ops(), SWAP)
		check("one-sided exchange has a named unconfirmed verdict",
			lastEvent("queue_reciprocal_swap_unconfirmed") ~= nil, true)
		check("one-sided exchange did not report success", lastEvent("queue_reciprocal_swap_landed"), nil)

		witness()
		applyOrders(player, PID, 49, exchange())
		host.units[WARRIOR].y, host.units[ARCHER].y = 20, 21
		host.units[ARCHER].moves = 0
		queue.drain(player, PID, 49)
		check("landed swap never issues a tail after its actor spent movement", ops(ARCHER), "")
		check("landed swap preserves the other actor's legal tail",
			ops(WARRIOR), SWAP .. "," .. MOVE)

		witness()
		victories.VICTORY_TECHNOLOGY = true
		applyOrders(player, PID, 49, exchange())
		check("off-profile victory settings leave both orders on stock dispatch", ops(), "")
		check("off-profile victory settings cannot start an exchange", lastEvent("queue_reciprocal_swap_sent"), nil)
		victories.VICTORY_TECHNOLOGY = nil

		witness()
		local actions = exchange()
		table.insert(actions, 1, row(ARCHER, "RANGE_ATTACK", 21, 19))
		applyOrders(player, PID, 49, actions)
		check("a prior attack is not reordered into a first-step swap", ops(ARCHER), "UNITOPERATION_RANGE_ATTACK")
		check("a prior attack prevents duplicate movement", lastEvent("queue_reciprocal_swap_sent"), nil)

		-- In the six-player recordings both opening walks got move_no_path.
		-- The damaged unit was meant to keep walking after the exchange.
		config.MapScript, config.MapSize = "Continents.lua", "MAPSIZE_SMALL"
		config.RunTag = "civvis-20261223T170821Z"
		victories.VICTORY_TECHNOLOGY = true
		local six = function() return { PID, 1, 2, 3, 4, 5 } end
		local rivals = {}
		for id = 2, 5 do
			rivals[id] = rawget(Players, id)
			Players[id] = { GetScore = function() return 0 end }
		end
		PlayerManager.GetAliveMajorIDs = six
		local HURT, FRESH = 1835024, 851975
		GameInfo.Units.UNIT_HEAVY_CHARIOT = {
			UnitType = "UNIT_HEAVY_CHARIOT", Domain = "DOMAIN_LAND",
			FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 28,
		}
		local function relief()
			reset(); LOG = {}
			host.units[HURT] = { id = HURT, kind = "UNIT_HEAVY_CHARIOT", x = 43, y = 32, moves = 3, damage = 77 }
			host.units[FRESH] = { id = FRESH, kind = "UNIT_HEAVY_CHARIOT", x = 43, y = 33, moves = 3 }
			return { row(HURT, "MOVE_TO", 43, 33), row(HURT, "MOVE_TO", 43, 34),
				row(HURT, "MOVE_TO", 42, 35), row(FRESH, "MOVE_TO", 43, 32) }
		end
		applyOrders(player, PID, 67, relief())
		check("both blocked chariot walks need just one exchange", ops(), SWAP)
		check("the retreat waits for both positions", lastEvent("queue_reciprocal_swap_landed"), nil)
		host.units[HURT].y = 33
		queue.drain(player, PID, 67)
		check("one observed arrival cannot release a chariot", ops(), SWAP)
		host.units[FRESH].y = 32
		queue.drain(player, PID, 67)
		check("the confirmed exchange releases just the first retreat step", ops(), SWAP .. "," .. MOVE)
		check("first retreat stays on course", host.units[HURT].pendingY, 34)
		host.arrive(HURT)
		queue.drain(player, PID, 67)
		check("the second retreat still follows the first", host.units[HURT].pendingY, 35)
		host.arrive(HURT)
		queue.drain(player, PID, 67)
		check("exchange and withdrawal finished", queue.pendingCount(), 0)

		local stand = relief()
		host.units[HURT].damage = 0
		applyOrders(player, PID, 67, stand)
		check("two healthy walkers keep their usual orders", lastEvent("queue_reciprocal_swap_sent"), nil)
		stand = relief()
		host.units[FRESH].damage = 65
		applyOrders(player, PID, 67, stand)
		check("the covering unit has to be fit", lastEvent("queue_reciprocal_swap_sent"), nil)
		PlayerManager.GetAliveMajorIDs = function() return { PID, 1 } end
		applyOrders(player, PID, 67, relief())
		check("a different field on this map keeps the ordinary walks", lastEvent("queue_reciprocal_swap_sent"), nil)
		PlayerManager.GetAliveMajorIDs = six
		stand = relief()
		host.refuse[HURT] = { [SWAP] = true }
		applyOrders(player, PID, 67, stand)
		check("a chariot may leave only after an accepted exchange", ops(), "")
		check("no retreat through a refused exchange", queue.pendingCount(), 0)
		local hotseat = config.Hotseat
		config.Hotseat = true
		check("a hotseat command stream is unchanged", queue.reciprocalFirsts(relief()), nil)
		config.Hotseat = hotseat

		withRivalTurn(config, function(mode)
			applyOrders(player, PID, 67, relief())
			check(mode .. " blocked retreat sends one swap", ops(), SWAP)
			host.units[HURT].y = 33
			queue.drain(player, PID, 67)
			check(mode .. " waits for the covering unit", ops(), SWAP)
			host.units[FRESH].y = 32
			queue.drain(player, PID, 67)
			check(mode .. " continues after both land", ops(), SWAP .. "," .. MOVE)
			check(mode .. " retreat stays on course", host.units[HURT].pendingY, 34)
			local moves = relief()
			host.units[FRESH].damage = 70
			applyOrders(player, PID, 67, moves)
			check(mode .. " leaves wounded cover alone", lastEvent("queue_reciprocal_swap_sent"), nil)
			moves = relief()
			host.refuse[HURT] = { [SWAP] = true }
			applyOrders(player, PID, 67, moves)
			check(mode .. " rejected swap does not start a retreat", queue.pendingCount(), 0)
			CivvisSolo.open = function() return false end
			applyOrders(player, PID, 67, relief())
			check(mode .. " handoff keeps the ordinary walks", lastEvent("queue_reciprocal_swap_sent"), nil)
		end)

		-- The second pair on t93 used different unit types and only one
		-- further step. A full-health guard can stand in for the Courser.
		config.RunTag = "civvis-20261224T012700Z"
		GameInfo.Units.UNIT_COURSER = {
			UnitType = "UNIT_COURSER", Domain = "DOMAIN_LAND",
			FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 46,
		}
		GameInfo.Units.UNIT_HORSEMAN = {
			UnitType = "UNIT_HORSEMAN", Domain = "DOMAIN_LAND",
			FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 36,
		}
		reset(); LOG = {}
		local runner, guard = 3538971, 1900557
		host.units[runner] = {id = runner, kind = "UNIT_COURSER", x = 21, y = 23, damage = 74, moves = 5}
		host.units[guard] = {id = guard, kind = "UNIT_HORSEMAN", x = 21, y = 22, moves = 4}
		applyOrders(player, PID, 93, { row(runner, "MOVE_TO", 21, 22),
			row(runner, "MOVE_TO", 20, 22), row(guard, "MOVE_TO", 21, 23) })
		check("a Horseman may cover a Courser", ops(), SWAP)
		host.units[runner].y, host.units[guard].y = 22, 23
		queue.drain(player, PID, 93)
		check("the Courser finishes the withdrawal", host.units[runner].pendingX, 20)
		check("the replacement stays at the front", ops(guard), "")
		GameInfo.Units.UNIT_COURSER, GameInfo.Units.UNIT_HORSEMAN = nil, nil
		GameInfo.Units.UNIT_HEAVY_CHARIOT = nil
		for id = 2, 5 do Players[id] = rivals[id] end

		for k, prior in pairs(saved) do config[k] = prior[1] end
		Game.IsVictoryEnabled, PlayerManager.GetAliveMajorIDs = oldVictory, oldMajors
		Players[1] = oldRival
		reset()
	end

	-- A civilian shares a plot with a soldier: the host has a path and nothing waits.
	column("UNIT_SETTLER")
	applyOrders(player, PID, 7, {follow(), lead()})
	check("stack: a civilian onto a soldier's plot is not queued", waited(), false)
	check("stack: it is simply moved", ops(BEHIND), "UNITOPERATION_MOVE_TO")

	-- The unit ahead never leaves: the wait ends by name after its few ticks.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	for _ = 1, 5 do queue.drain(player, PID, 7) end
	check("stuck ahead: the follower is still waiting at five ticks", queue.pending[BEHIND] ~= nil, true)
	queue.drain(player, PID, 7)
	check("stuck ahead: at six it is released", queue.pending[BEHIND], nil)
	check("stuck ahead: nothing was asked of the host for it", ops(BEHIND), "")
	-- The queue's summary is written when the last watch (the unit ahead) settles.
	host.arrive(AHEAD)
	queue.drain(player, PID, 7)
	check("stuck ahead: by name", (lastEvent("orders_queue") or ""):find("queue_move_departure_not_clear", 1, true) ~= nil, true)

	-- Montezuma t114: four occupied plots clear in the same 0.797 s game
	-- burst, after six callbacks at 0.569 s. Keep the original follower rows
	-- rather than requiring a fresh replan frame to submit identical moves.
	local oldElapsed = UI.GetElapsedTime
	local pulse = 50
	UI.GetElapsedTime = function() return pulse end
	local function tickAt(offset)
		pulse = 50 + offset
		queue.drain(player, PID, 7)
	end
	local function firstSix()
		for _, offset in ipairs({0.08, 0.16, 0.25, 0.34, 0.45, 0.569}) do tickAt(offset) end
	end
	column()
	local fourRows, leaders, followers = {follow(), lead()}, {AHEAD}, {BEHIND}
	for n = 1, 3 do
		local head, tail, y = AHEAD + n, BEHIND + n, 5 + n * 2
		host.units[head] = {id = head, kind = "UNIT_WARRIOR", x = 5, y = y, moves = 2}
		host.units[tail] = {id = tail, kind = "UNIT_ARCHER", x = 4, y = y, moves = 2}
		fourRows[#fourRows + 1] = row(tail, "MOVE_TO", 5, y)
		fourRows[#fourRows + 1] = row(head, "MOVE_TO", 6, y)
		leaders[#leaders + 1], followers[#followers + 1] = head, tail
	end
	applyOrders(player, PID, 7, fourRows)
	firstSix()
	for _, id in ipairs(followers) do
		check("t114: each follower still waits beyond six packed callbacks", queue.pending[id] ~= nil, true)
		check("t114: can't move into the occupied plot", ops(id), "")
	end
	for _, id in ipairs(leaders) do host.arrive(id) end
	tickAt(0.797)
	for i, id in ipairs(followers) do
		check("t114: all four original moves are sent once within the batch", ops(id), "UNITOPERATION_MOVE_TO")
		host.arrive(id)
		check("t114: the destination is unchanged", host.units[id].x .. "," .. host.units[id].y, "5," .. (5 + (i-1) * 2))
	end
	tickAt(0.85)
	check("t114: no abandonment or replan needed", lastEvent("queue_move_departure_abandoned"), nil)
	check("t114: release telemetry distinguishes added grace",
		(lastEvent("queue_move_departure_released") or ""):find('"grace":true', 1, true) ~= nil, true)
	check("t114: queue drains", queue.pendingCount(), 0)

	-- civvis-t12-20261224T191127Z t107. The original Archer's walk
	-- and shot both disappeared at 1.247 s. Its blocker left at 1.803 s.
	column()
	applyOrders(player, PID, 7, {follow(), row(BEHIND, "RANGE_ATTACK", 7, 5), lead()})
	firstSix()
	tickAt(1.247)
	check("t107: retain the Archer's orders while the blocker leaves", queue.pending[BEHIND] ~= nil, true)
	check("t107: neither action fires through the blocker", ops(BEHIND), "")
	host.arrive(AHEAD)
	tickAt(1.803)
	check("t107: dispatch the walk only", ops(BEHIND), "UNITOPERATION_MOVE_TO")
	host.arrive(BEHIND)
	tickAt(1.9)
	check("t107: shoot once from the new position", ops(BEHIND), "UNITOPERATION_MOVE_TO,UNITOPERATION_RANGE_ATTACK")
	check("t107: queue drains", queue.pendingCount(), 0)

	-- A genuinely stuck departure still fails within the bounded grace.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	firstSix()
	tickAt(1.84)
	check("timed out: accepted unit did not clear within the grace period", queue.pending[BEHIND], nil)
	check("timed out: follower has no speculative move", ops(BEHIND), "")

	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	for _ = 1, 6 do tickAt(0.08) end
	check("frozen clock: no grace beyond six callbacks", queue.pending[BEHIND], nil)
	check("frozen clock: no speculative move", ops(BEHIND), "")

	-- A single render frame can run the queue repeatedly. Reproduce the
	-- t143 Apostle column with a fixed UI clock and an accepted walk.
	do
		local config
		for i = 1, 60 do
			local name, value = debug.getupvalue(applyOrders, i)
			if name == "cfg" then config = value; break end
		end
		local oldTurn = Game.GetCurrentGameTurn
		-- As if the built-in engine had not asked for the walk at once (above).
		local atOnce = queue.followAtOnce
		queue.followAtOnce = function() end
		withRivalTurn(config, function(mode)
			local function start(archer)
				Game.GetCurrentGameTurn = function() return 7 end
				column(archer and "UNIT_ARCHER" or "UNIT_GURU")
				if not archer then host.units[AHEAD].kind = "UNIT_APOSTLE" end
				pulse = 50
				applyOrders(player, PID, 7, archer and {follow(), row(BEHIND, "RANGE_ATTACK", 7, 5), lead()}
					or {lead(), follow()})
				for _ = 1, 5 do tickAt(0) end
			end
			start()
			tickAt(0)
			check(mode .. " burst: sixth poll keeps the blocked walk", queue.pending[BEHIND] ~= nil, true)
			check(mode .. " burst: no movement through the Apostle", ops(BEHIND), "")
			host.arrive(AHEAD)
			tickAt(0)
			check(mode .. " burst: walk as soon as the Apostle leaves", ops(BEHIND), "UNITOPERATION_MOVE_TO")
			check(mode .. " burst: record the extension",
				(lastEvent("queue_move_departure_released") or ""):find('"grace":true', 1, true) ~= nil, true)

			start(true)
			for _ = 6, 9 do tickAt(0) end
			check(mode .. " burst: neither move nor shot through an occupant", ops(BEHIND), "")
			host.arrive(AHEAD)
			tickAt(0.04)
			check(mode .. " burst: only the move after clearance", ops(BEHIND), "UNITOPERATION_MOVE_TO")
			host.arrive(BEHIND)
			tickAt(0.06)
			check(mode .. " burst: fire from the new tile once", ops(BEHIND), "UNITOPERATION_MOVE_TO,UNITOPERATION_RANGE_ATTACK")

			start()
			for _ = 6, 18 do tickAt(0) end
			check(mode .. " burst: absolute cap", queue.pending[BEHIND], nil)
			check(mode .. " burst: no move after timeout", ops(BEHIND), "")

			-- A busy batch on turn 194 made all 18 polls while other
			-- units were crossing the map. Simulate a third unit landing.
			local function landed(id)
				host.units[id] = {id = id, kind = "UNIT_WARRIOR", x = 9, y = 7, moves = 1}
				queue.watch(id, {x = 9, y = 7}, {x = 8, y = 7}, "MOVE_TO")
			end
			local function busy(last)
				start()
				for i = 6, 17 do
					queue.ticks = i
					if i == last then landed(AHEAD + 1) end
					tickAt(0)
				end
				queue.ticks = 18
			end
			busy(17)
			tickAt(0)
			check(mode .. " busy: keep the walk while a watched column moves", queue.pending[BEHIND] ~= nil, true)
			check(mode .. " busy: do not move through the occupied plot", ops(BEHIND), "")
			host.arrive(AHEAD)
			queue.ticks = 19
			tickAt(0.04)
			check(mode .. " busy: original walk on clearance", ops(BEHIND), "UNITOPERATION_MOVE_TO")
			host.arrive(BEHIND)
			tickAt(0.05)
			check(mode .. " busy: sent once and drained", queue.pendingCount(), 0)
			check(mode .. " busy: no repeat", ops(BEHIND), "UNITOPERATION_MOVE_TO")

			busy(11)
			tickAt(0)
			check(mode .. " busy: earlier traffic has gone quiet", queue.pending[BEHIND], nil)
			busy(17)
			queue.dropWatch(AHEAD, queue.pending[AHEAD])
			tickAt(0.1)
			check(mode .. " busy: no extension without the leading walk", queue.pending[BEHIND], nil)
			busy(17)
			tickAt(-1)
			check(mode .. " busy: no extension on a backwards clock", queue.pending[BEHIND], nil)
			busy(17)
			tickAt(1.76)
			check(mode .. " busy: still respect elapsed time", queue.pending[BEHIND], nil)
			busy(17)
			for i = 18, 24 do
				queue.ticks = i
				if i == 21 then landed(AHEAD + 2) end
				tickAt(0.04)
				if i == 23 then check(mode .. " busy: traffic is still landing", queue.pending[BEHIND] ~= nil, true) end
			end
			check(mode .. " busy: capped even if the leader never clears", queue.pending[BEHIND], nil)
			check(mode .. " busy: no move after timeout", ops(BEHIND), "")

			for _, case in ipairs({"ended", "turn", "wrong id", "lost watch", "same plot", "backwards", "elapsed"}) do
				start()
				local oldSent = UI.HasSentTurnComplete
				if case == "ended" then UI.HasSentTurnComplete = function() return true end
				elseif case == "turn" then Game.GetCurrentGameTurn = function() return 8 end
				elseif case == "wrong id" then host.units[AHEAD].id = AHEAD + 65536
				elseif case == "lost watch" then queue.pending[AHEAD].expect = nil
				elseif case == "same plot" then queue.pending[AHEAD].expect = {x = 5, y = 5} end
				tickAt(case == "backwards" and -1 or case == "elapsed" and 1.76 or 0)
				check(mode .. " " .. case .. ": no extension", queue.pending[BEHIND], nil)
				check(mode .. " " .. case .. ": no speculative move", ops(BEHIND), "")
				UI.HasSentTurnComplete = oldSent
			end
		end)
		queue.followAtOnce = atOnce
		Game.GetCurrentGameTurn = oldTurn
	end

	-- A high-frequency callback burst cannot outrun the hard total cap.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	for i = 1, 18 do tickAt(i / 100) end
	check("rapid callbacks: absolute 18-pass bound remains", queue.pending[BEHIND], nil)

	-- A native lookup failure is not a vacated plot, nor a submitted move.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	local oldGetUnit = UnitManager.GetUnit
	UnitManager.GetUnit = function(pid, id)
		if id == AHEAD then error("native occupant temporarily unreadable") end
		return oldGetUnit(pid, id)
	end
	firstSix()
	check("unreadable: ends at six without extending the old budget", queue.pending[BEHIND], nil)
	check("unreadable: does not send the follower into uncertain ground", ops(BEHIND), "")
	check("unreadable: the receipt is distinct from a submitted departure",
		field(lastEvent("queue_move_departure_abandoned"), "ahead"), "unreadable")
	UnitManager.GetUnit = oldGetUnit
	UI.GetElapsedTime = oldElapsed

	-- A column of three: the last unit's occupant is itself waiting, and those
	-- ticks are not counted against it. civvis-20261115T100810Z and 101703Z:
	-- 50 and 48 unit-turns timed out at six ticks, about half of them a third
	-- or later unit of a column.
	local THIRD = 1572875
	local function three()
		column()
		host.units[THIRD] = {id = THIRD, kind = "UNIT_WARRIOR", x = 3, y = 5, moves = 2}
	end
	three()
	applyOrders(player, PID, 7, {row(THIRD, "MOVE_TO", 4, 5), follow(), lead()})
	for _ = 1, 5 do queue.drain(player, PID, 7) end
	check("three: both followers still wait while the head has not left", queue.pending[BEHIND] ~= nil and queue.pending[THIRD] ~= nil, true)
	host.arrive(AHEAD)
	queue.drain(player, PID, 7)
	check("three: the second unit moves once the head has left", ops(BEHIND), "UNITOPERATION_MOVE_TO")
	check("three: the third is not refused because the second has left the queue", queue.pending[THIRD] ~= nil, true)
	for _ = 1, 4 do queue.drain(player, PID, 7) end
	check("three: the third still waits past six ticks in all: the first five were not its own", queue.pending[THIRD] ~= nil, true)
	host.arrive(BEHIND)
	queue.drain(player, PID, 7)
	check("three: and moves once the second has left", ops(THIRD), "UNITOPERATION_MOVE_TO")
	check("three: nothing was abandoned", lastEvent("queue_move_departure_abandoned"), nil)

	-- The host's operation event reaches the queue before the unit's plot read
	-- changes, so the watch on the unit ahead is dropped while it still stands
	-- on the plot. That is a unit leaving, not a unit stuck: #5328 read "no
	-- queue entry" as stuck and gave up at tick 2 on 34 and 132 followers in
	-- civvis-20261115T105844Z and 110627Z; 33 and 128 of the units ahead then
	-- left, nearly all within 0.3 s.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	queue.drain(player, PID, 7)
	queue.noteUnitEvent(PID, PID, AHEAD)
	queue.drain(player, PID, 7)
	-- The host's path says this walk lands this turn, so its watch is held up
	-- to three ticks for the plot read to change (`waitsToLand`), then dropped.
	check("event first: the watch on the unit ahead is held for the landing", queue.pending[AHEAD] ~= nil, true)
	for _ = 1, 3 do queue.drain(player, PID, 7) end
	check("event first: the watch on the unit ahead is gone", queue.pending[AHEAD], nil)
	check("event first: and it still stands on the plot", host.units[AHEAD].x, 5)
	check("event first: the follower still waits", queue.pending[BEHIND] ~= nil, true)
	check("event first: nothing was abandoned", lastEvent("queue_move_departure_abandoned"), nil)
	host.arrive(AHEAD)
	queue.drain(player, PID, 7)
	check("event first: the follower moves when the plot read changes", ops(BEHIND), "UNITOPERATION_MOVE_TO")
	-- ...and one that never leaves is still given up on at six counted ticks.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	queue.drain(player, PID, 7)
	queue.noteUnitEvent(PID, PID, AHEAD)
	for _ = 1, 4 do queue.drain(player, PID, 7) end
	check("event first, never leaves: still waiting at five ticks", queue.pending[BEHIND] ~= nil, true)
	queue.drain(player, PID, 7)
	check("event first, never leaves: given up on at six", queue.pending[BEHIND], nil)
	check("event first, never leaves: named as leaving, not stuck",
		(lastEvent("queue_move_departure_abandoned") or ""):find('"ahead":"leaving"', 1, true) ~= nil, true)

	-- The unit ahead was ordered to move and its move was refused: it has no
	-- order in flight, so the follower is released at once, not at six ticks.
	column()
	host.refuse[AHEAD] = { UNITOPERATION_MOVE_TO = true }
	applyOrders(player, PID, 7, {follow(), lead()})
	check("refused ahead: the follower was queued", waited(), true)
	queue.drain(player, PID, 7)
	check("refused ahead: and is released on the first tick", queue.pending[BEHIND], nil)
	check("refused ahead: by name", (lastEvent("queue_move_departure_abandoned") or ""):find('"ahead":"stuck"', 1, true) ~= nil, true)
	check("refused ahead: nothing was asked of the host for it", ops(BEHIND), "")
	host.refuse[AHEAD] = nil

	-- The whole wait is bounded: a column whose head never leaves gives up.
	three()
	applyOrders(player, PID, 7, {row(THIRD, "MOVE_TO", 4, 5), follow(), lead()})
	for _ = 1, 18 do queue.drain(player, PID, 7) end
	check("bounded: the third unit gives up at three units' worth of ticks", queue.pending[THIRD], nil)

	-- Two units sent to one plot: only one waits for it. The other is refused
	-- at once, as it was before the wait existed, and its follow-up with it.
	-- civvis-20261115T100810Z t29 and 104039Z t111: both waited, one took the
	-- plot, and the other's accepted move never started, so its FORTIFY held
	-- the frame to the cap (5.8 s and 5.9 s).
	three()
	host.units[THIRD].x, host.units[THIRD].y = 4, 6
	applyOrders(player, PID, 7, {follow(), row(THIRD, "MOVE_TO", 5, 5), row(THIRD, "FORTIFY"), lead()})
	check("one plot: the first unit sent to it waits", queue.pending[BEHIND] ~= nil, true)
	check("one plot: the second does not", queue.pending[THIRD], nil)
	check("one plot: it is refused as the host would refuse it",
		(lastEvent("orders") or ""):find("move_no_path", 1, true) ~= nil, true)
	check("one plot: nothing was asked of the host for it", ops(THIRD), "")
	host.arrive(AHEAD)
	queue.drain(player, PID, 7)
	check("one plot: the unit that waited takes it", ops(BEHIND), "UNITOPERATION_MOVE_TO")
	host.arrive(BEHIND)
	queue.drain(player, PID, 7)
	check("one plot: and nothing is left holding the frame", queue.pendingCount(), 0)
	-- A unit of another class is no rival for the plot: it never waited.
	three()
	host.units[THIRD].kind, host.units[THIRD].x, host.units[THIRD].y = "UNIT_SETTLER", 4, 6
	applyOrders(player, PID, 7, {row(THIRD, "MOVE_TO", 5, 5), follow(), lead()})
	check("one plot: a civilian headed there does not take the soldier's wait", queue.pending[BEHIND] ~= nil, true)
	check("one plot: and moves at once itself", ops(THIRD), "UNITOPERATION_MOVE_TO")

	-- The unit ahead is gone (killed, consumed): nothing pins the follower.
	column()
	applyOrders(player, PID, 7, {follow(), lead()})
	host.units[AHEAD].gone = true
	queue.drain(player, PID, 7)
	check("gone ahead: the follower moves", ops(BEHIND), "UNITOPERATION_MOVE_TO")

	GameInfo.Units, Game.GetLocalPlayer = oldUnits, oldLocal
	UnitManager.GetMoveToPathEx = nil
	Map.GetPlotIndex = nil
	reset()
end

-- The Gilgamesh t57 War-Cart wanted to cross a tile held by a Slinger that
-- was upgrading. The host refused the first walk and discarded its intended
-- destination. Use that destination only with a complete alternate quote.
do
	local config
	for i = 1, 100 do
		local name, value = debug.getupvalue(applyOrders, i)
		if name == "cfg" then config = value; break end
	end
	assert(config ~= nil, "fixture must configure the actual order application")
	local profile = {
		CivvisDecides = true, Difficulty = "DIFFICULTY_DEITY", MapScript = "Pangaea.lua",
		MapSize = "MAPSIZE_DUEL", GameSpeed = "GAMESPEED_ONLINE", RunTag = "civvis-t9-20261203T181627Z",
	}
	local saved = {}
	for k, v in pairs(profile) do saved[k] = { config[k] }; config[k] = v end
	local oldVictory, oldMajors = Game.IsVictoryEnabled, PlayerManager.GetAliveMajorIDs
	local oldUnits, oldPlotIndex, oldPlotByIndex = GameInfo.Units, Map.GetPlotIndex, Map.GetPlotByIndex
	local oldPath, oldRival = UnitManager.GetMoveToPathEx, rawget(Players, 1)
	local victories = { VICTORY_CONQUEST = true, VICTORY_SCORE = true }
	Game.IsVictoryEnabled = function(tag) return victories[tag] == true end
	PlayerManager.GetAliveMajorIDs = function() return { PID, 1 } end
	Players[1] = { GetScore = function() return 0 end }
	local CART, SLINGER = 1507338, 262146
	GameInfo.Units = {
		UNIT_SUMERIAN_WAR_CART = { UnitType = "UNIT_SUMERIAN_WAR_CART", Domain = "DOMAIN_LAND",
			FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 30, RangedCombat = 0 },
		UNIT_SLINGER = { UnitType = "UNIT_SLINGER", Domain = "DOMAIN_LAND",
			FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 5, RangedCombat = 15 },
	}
	Map.GetPlotIndex = function(x, y) return y * 100 + x end
	Map.GetPlotByIndex = function(index)
		return { IsWater = function() return false end, IsImpassable = function() return false end,
			GetX = function() return index % 100 end, GetY = function() return math.floor(index / 100) end }
	end
	local approach, blocked, waypoint = 1325, 1425, 1524
	local arrivalTurn, firstBlocked, detourCrossesBlock, quoteChanges, waypointQuotes
	UnitManager.GetMoveToPathEx = function(unit, target)
		local from = Map.GetPlotIndex(unit:GetX(), unit:GetY())
		if unit:GetID() == CART and target == blocked and firstBlocked then return { plots = { from }, turns = { 0 } } end
		if unit:GetID() == CART and from == approach and target == waypoint then
			waypointQuotes = waypointQuotes + 1
			local last = quoteChanges and waypointQuotes > 1 and 2 or arrivalTurn
			return { plots = { from, detourCrossesBlock and blocked or 1324, 1424, target },
				turns = { 0, 1, 1, last } }
		end
		return { plots = { from, target }, turns = { 0, 1 } }
	end
	local function witness()
		reset(); LOG = {}
		host.units[CART] = { id = CART, kind = "UNIT_SUMERIAN_WAR_CART", x = 25, y = 13, moves = 4 }
		host.units[SLINGER] = { id = SLINGER, kind = "UNIT_SLINGER", x = 25, y = 14, moves = 2 }
		arrivalTurn, firstBlocked, detourCrossesBlock, quoteChanges, waypointQuotes = 1, true, false, false, 0
	end
	local function route()
		return { row(CART, "MOVE_TO", 25, 14), row(CART, "MOVE_TO", 24, 15), row(SLINGER, "UPGRADE") }
	end
	local MOVE = "UNITOPERATION_MOVE_TO"

	witness()
	applyOrders(player, PID, 57, route())
	check("stationary stack runs one native move in the actual recorded order list", ops(CART), MOVE)
	check("stationary stack uses the intended later waypoint x", host.units[CART].pendingX, 24)
	check("stationary stack uses the intended later waypoint y", host.units[CART].pendingY, 15)
	check("stationary stack records only the native request, not arrival",
		lastEvent("queue_stationary_route") ~= nil, true)
	check("stationary stack logs the bypassed prefix separately",
		field(lastEvent("queue_stationary_route"), "skipped"), 1)
	host.arrive(CART)
	queue.drain(player, PID, 57)
	check("stationary stack waypoint settles normally", queue.pendingCount(), 0)

	for _, index in ipairs({1, 2}) do
		witness()
		local path = route()
		path[index]._civvis_settler_barbarian_combat_hold = true
		applyOrders(player, PID, 57, path)
		check("stationary stack respects held leg " .. index, ops(CART), "")
		check("stationary stack keeps safety refusal " .. index, lastEvent("queue_stationary_route"), nil)
	end

	witness()
	local sequence = route()
	table.insert(sequence, 3, row(CART, "MOVE_TO", 24, 16))
	applyOrders(player, PID, 57, sequence)
	queue.drain(player, PID, 57)
	check("stationary stack leaves the later walk behind its confirmed waypoint", ops(CART), MOVE)
	host.arrive(CART)
	queue.drain(player, PID, 57)
	check("stationary stack later walk issues after native arrival", ops(CART), MOVE .. "," .. MOVE)
	check("stationary stack later walk keeps the intended y", host.units[CART].pendingY, 16)

	witness()
	arrivalTurn = 2
	applyOrders(player, PID, 57, route())
	check("stationary stack refuses a waypoint that would carry movement to next turn", ops(CART), "")
	check("stationary stack sends no partial host path", lastEvent("queue_stationary_route"), nil)

	witness()
	quoteChanges = true
	applyOrders(player, PID, 57, route())
	check("changed native quote never sends a partial waypoint", ops(CART), "")
	check("changed native quote is named rather than blamed on the original route",
		(lastEvent("orders") or ""):find("move_waypoint_quote_changed", 1, true) ~= nil, true)

	witness()
	detourCrossesBlock = true
	applyOrders(player, PID, 57, route())
	check("stationary stack rejects a quoted detour through the blocked tile", ops(CART), "")

	witness()
	local withOther = route()
	table.insert(withOther, 2, row(SLINGER, "RANGE_ATTACK", 26, 15))
	applyOrders(player, PID, 57, withOther)
	check("stationary stack does not pick a waypoint across an intervening shot", ops(CART), "")

	witness()
	applyOrders(player, PID, 57, {row(CART, "MOVE_TO", 25, 14), row(CART, "MOVE_TO", 24, 15),
		row(SLINGER, "MOVE_TO", 24, 14)})
	check("departing stack keeps the ordinary column wait", ops(CART), "")
	check("departing stack is not bypassed", lastEvent("queue_stationary_route"), nil)
	check("departing stack was still asked to lead", ops(SLINGER), MOVE)

	witness()
	host.units[SLINGER].y = 12
	firstBlocked = false
	applyOrders(player, PID, 57, route())
	check("clear normal route preserves both legs", host.units[CART].pendingY, 14)
	check("clear normal route is not replaced", lastEvent("queue_stationary_route"), nil)

	witness()
	victories.VICTORY_TECHNOLOGY = true
	applyOrders(player, PID, 57, route())
	check("non-T9 victory setup does not get a reroute", ops(CART), "")

	withRivalTurn(config, function(mode)
		witness()
		applyOrders(player, PID, 57, route())
		check(mode .. " bypasses a blocked waypoint", ops(CART), MOVE)
		check(mode .. " keeps the planned destination", host.units[CART].pendingY, 15)
		witness()
		detourCrossesBlock = true
		applyOrders(player, PID, 57, route())
		check(mode .. " rejects a blocked detour", ops(CART), "")
		witness()
		arrivalTurn = 2
		applyOrders(player, PID, 57, route())
		check(mode .. " rejects a next-turn arrival", ops(CART), "")
		witness()
		CivvisSolo.person = function() return PID end
		applyOrders(player, PID, 57, route())
		check(mode .. " never reroutes the human player's walk", ops(CART), "")
	end)

	-- The duel detour above cannot save a column that needs
	-- to cross the occupied plot. Here every hex including the blocker
	-- must match the issued walk. Recheck the quote on dispatch.
	config.MapScript, config.MapSize, config.RunTag = "Continents.lua", "MAPSIZE_SMALL", "civvis-20261223T170821Z"
	local rivals, diplomacy = {}, player.GetDiplomacy
	player.GetDiplomacy = function()
		return { HasMet = function() return false end, IsAtWarWith = function() return false end }
	end
	for id = 1, 5 do
		rivals[id] = rawget(Players, id)
		Players[id] = { GetScore = function() return 0 end, GetCities = player.GetCities }
	end
	PlayerManager.GetAliveMajorIDs = function() return {PID, 1, 2, 3, 4, 5} end
	local HURT, FRONT, BACK = 1835024, 393220, 1572876
	GameInfo.Units.UNIT_HEAVY_CHARIOT = { Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT",
		Combat = 28, RangedCombat = 0, UnitType = "UNIT_HEAVY_CHARIOT" }
	GameInfo.Units.UNIT_ARCHER = { Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT",
		Combat = 15, RangedCombat = 25, UnitType = "UNIT_ARCHER" }
	GameInfo.Units.UNIT_TRADER = { Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_CIVILIAN",
		Combat = 0, RangedCombat = 0, UnitType = "UNIT_TRADER" }
	local function withdrawal(mode)
		reset(); LOG = {}
		host.units[HURT] = { id = HURT, kind = "UNIT_HEAVY_CHARIOT", x = 42, y = 32, moves = 3, damage = 47 }
		host.units[FRONT] = { id = FRONT, kind = "UNIT_ARCHER", x = 42, y = 33, moves = 2 }
		host.units[BACK] = { id = BACK, kind = "UNIT_ARCHER", x = 43, y = 34, moves = 2 }
		local trail = {row(HURT, "MOVE_TO", 42, 33), row(HURT, "MOVE_TO", 43, 34), row(HURT, "MOVE_TO", 42, 35)}
		if mode == "trader" or mode == "blocked_end" then
			host.units[12] = {id = 12, kind = mode == "trader" and "UNIT_TRADER" or "UNIT_ARCHER", x = 42, y = 35}
		elseif mode == "healthy" then host.units[HURT].damage = 0
		elseif mode == "embarked" then host.units[HURT].embarked = true
		elseif mode == "refused" then host.refuse[HURT] = { UNITOPERATION_MOVE_TO = true }
		elseif mode == "shadow" then trail[3]._civvis_escort_shadow = true
		elseif mode == "held" then trail[2]._civvis_settler_barbarian_combat_hold = true
		elseif mode == "other" then table.insert(trail, 2, row(FRONT, "RANGE_ATTACK", 44, 32))
		elseif mode == "strike" then trail[4] = row(HURT, "ATTACK", 43, 35)
		elseif mode == "departing" then trail[4] = row(FRONT, "MOVE_TO", 41, 33)
		end
		local reads = 0
		UnitManager.GetMoveToPathEx = function(unit, target)
			local from = Map.GetPlotIndex(unit:GetX(), unit:GetY())
			if unit:GetID() == HURT and target == 3342 and mode ~= "open" then
				return { plots = {from}, turns = {0} }
			elseif unit:GetID() == HURT and target == 3542 then
				reads = reads + 1
				local changed = mode == "detour" or (mode == "revised" and reads > 1)
				return { plots = { from, changed and 3341 or 3342, 3443, 3542 },
					turns = { 0, 1, 1, mode == "late" and 2 or 1 } }
			end
			return { plots = {from, target}, turns = {0, 1} }
		end
		applyOrders(player, PID, 70, trail)
	end
	withdrawal()
	check("t70 crosses two stationary Archers with one request", ops(HURT), MOVE)
	check("t70 targets the planned safe end of the walk", host.units[HURT].pendingY, 35)
	check("t70 does not mark the Archers' plots as arrivals", field(lastEvent("queue_stationary_route"), "skipped"), 2)
	host.arrive(HURT)
	queue.drain(player, PID, 70)
	check("the retreat settles after native arrival", queue.pendingCount(), 0)
	withdrawal("trader")
	check("a civilian is on another layer at the destination", host.units[HURT].pendingY, 35)
	for _, mode in ipairs({"blocked_end", "healthy", "held", "other", "strike", "departing",
			"late", "detour", "revised", "embarked", "refused", "shadow"}) do
		withdrawal(mode)
		check("no replacement walk with " .. mode, ops(HURT), "")
		if mode == "revised" then
			check("a changed intermediate plot cancels the walk even when the target and turn still match",
				(lastEvent("orders") or ""):find("move_waypoint_quote_changed", 1, true) ~= nil, true)
		end
	end
	local sight = rawget(PlayersVisibility, PID)
	PlayersVisibility[PID] = { IsVisible = function(_, x, y) return x ~= 43 or y ~= 34 end }
	withdrawal()
	check("a hidden second waypoint cannot be used", ops(HURT), "")
	PlayersVisibility[PID] = sight
	withdrawal("open")
	check("a usable first leg still takes precedence", host.units[HURT].pendingY, 33)
	withRivalTurn(config, function(mode)
		withdrawal()
		check(mode .. " crosses the stationary line", host.units[HURT].pendingY, 35)
		check(mode .. " crosses in one request", ops(HURT), MOVE)
		for _, problem in ipairs({"revised", "late", "detour", "departing", "held", "healthy"}) do
			withdrawal(problem)
			-- The first plot is being left: the built-in engine asks for that leg at once.
			check(mode .. " keeps column check " .. problem, ops(HURT),
				problem == "departing" and mode == "built-in" and MOVE or "")
		end
	end)
	-- Same game t77. A Horseman is behind an Archer and can stop
	-- beside its Trader on the other side of the line.
	reset(); LOG = {}
	local HORSE = 2490384
	GameInfo.Units.UNIT_HORSEMAN = { UnitType = "UNIT_HORSEMAN", Domain = "DOMAIN_LAND",
		FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 36, RangedCombat = 0 }
	host.units[HORSE] = { id = HORSE, kind = "UNIT_HORSEMAN", x = 42, y = 35, moves = 4, damage = 41 }
	host.units[BACK] = { id = BACK, kind = "UNIT_ARCHER", x = 43, y = 36, moves = 2 }
	host.units[1310721] = { id = 1310721, kind = "UNIT_TRADER", x = 42, y = 37, moves = 0 }
	UnitManager.GetMoveToPathEx = function(unit, target)
		if target == 3643 then return { plots = {3542}, turns = {0} } end
		return { plots = {3542, 3643, target}, turns = {0, 1, 1} }
	end
	applyOrders(player, PID, 77, {row(HORSE, "MOVE_TO", 43, 36), row(HORSE, "MOVE_TO", 42, 37)})
	check("t77 orders one walk to the far side", ops(HORSE), MOVE)
	check("t77 the Trader can share the final tile", host.units[HORSE].pendingY, 37)
	PlayerManager.GetAliveMajorIDs = function() return { PID, 1 } end
	withdrawal()
	check("six-player relief stays out of duels", ops(HURT), "")

	-- single-20261224T140811Z-p1 t93f0. Cavalry's row 28 claimed
	-- (45,11). Rows 59-61 sent the 89 HP Courser there as a stop on
	-- its way to (46,13). Cavalry arrived first. The host reported
	-- move_noop no_path, then queue_follow_up_unlanded with the
	-- Courser still at (44,11) and all five moves left.
	local LEAD, RIDER = 9895998, 6422542
	local oldSolo, oldEnd = rawget(_G, "CivvisSolo"), UI.HasSentTurnComplete
	local oldFlag, oldHot, oldSeat = config.SoloSeat, config.Hotseat, Game.GetLocalPlayer
	Game.GetLocalPlayer = function() return PID end
	local oldGet, oldCombat = UnitManager.GetUnit, rawget(_G, "CombatManager")
	local oldLayer, oldSight = rawget(_G, "Units"), rawget(PlayersVisibility, PID)
	local mode
	Units = { GetUnitsInPlotLayerID = function(x, y)
		if mode == "foreign" and x == 46 and y == 12 then return {{ GetOwner = function() return 2 end }} end
		return {}
	end }
	PlayersVisibility[PID] = { IsVisible = function(_, x, y) return mode ~= "hidden" or x ~= 46 or y ~= 12 end,
		IsUnitVisible = function() return true end }
	UnitManager.GetUnit = function(pid, id)
		local u = oldGet(pid, id)
		if u then u.GetComponentID = function() return id end end
		return u
	end
	CombatManager = { IsAttackChangeWarState = function(id, x, y)
		if mode == "war" and id == RIDER and x == 46 and y == 12 then return {2} end
		return {}
	end }
	GameInfo.Units.UNIT_COURSER, GameInfo.Units.UNIT_CAVALRY = GameInfo.Units.UNIT_HORSEMAN, GameInfo.Units.UNIT_HORSEMAN
	local ground = Map.GetPlotByIndex
	Map.GetPlotByIndex = function(at)
		local p = ground(at)
		p.IsCity = function() return mode == "city" and at == 1246 end
		return p
	end
	CivvisSolo = { seat = PID, person = function() return mode == "human" and PID or 1 end,
		open = function() return mode ~= "closed" end }
	UI.HasSentTurnComplete = function() return false end
	local function march(case)
		mode = case
		config.SoloSeat, config.Hotseat = case ~= "ordinary", true
		reset(); LOG = {}
		host.units[LEAD] = { id = LEAD, kind = case == "trader" and "UNIT_TRADER" or "UNIT_CAVALRY",
			x = 48, y = 10, moves = 5 }
		host.units[RIDER] = { id = RIDER, kind = "UNIT_COURSER", x = 44, y = 11, moves = 5,
			damage = case == "healthy" and 0 or 11, embarked = case == "embarked" }
		local steps = {row(LEAD, "MOVE_TO", 45, 11), row(RIDER, "MOVE_TO", 45, 11),
			row(RIDER, "MOVE_TO", 46, 12), row(RIDER, "MOVE_TO", 46, 13)}
		if case == "departing" then steps[5] = row(LEAD, "MOVE_TO", 46, 10)
		elseif case == "ferry" then host.units[LEAD].embarked = true
		elseif case == "blocked" then host.units[12] = { id = 12, kind = "UNIT_ARCHER", x = 46, y = 13, moves = 2 }
		elseif case == "declined" then host.refuse[RIDER] = { UNITOPERATION_MOVE_TO = true }
		elseif case == "interrupted" then table.insert(steps, 3, row(LEAD, "FORTIFY"))
		elseif case == "attack" then steps[5] = row(RIDER, "ATTACK", 47, 13)
		elseif case == "refused" then host.refuse[LEAD] = { UNITOPERATION_MOVE_TO = true }
		elseif case == "future" then table.insert(steps, table.remove(steps, 1))
		elseif case == "reserved_end" then
			host.units[12] = { id = 12, kind = "UNIT_ARCHER", x = 47, y = 13, moves = 2 }
			steps[5] = row(12, "MOVE_TO", 46, 13)
		end
		local quotes = 0
		UnitManager.GetMoveToPathEx = function(unit, target)
			local from = Map.GetPlotIndex(unit:GetX(), unit:GetY())
			if unit:GetID() == RIDER and target == 1346 then
				quotes = quotes + 1
				local detour = case == "detour" or (case == "changed" and quotes > 1)
				return { plots = {from, 1145, detour and 1245 or 1246, target},
					turns = {0, 1, 1, case == "late" and 2 or 1} }
			end
			return { plots = {from, target}, turns = {0, 1} }
		end
		applyOrders(player, PID, 93, steps)
	end
	march()
	check("t93 cavalry's landing remains reserved", host.units[LEAD].pendingX, 45)
	check("t93 Courser requests only its eventual destination", host.units[RIDER].pendingY, 13)
	check("t93 route has one request per actor", #host.ops, 2)
	check("t93 retains the published destination", field(lastEvent("queue_stationary_route"), "skipped"), 2)
	host.arrive(LEAD); queue.drain(player, PID, 93)
	check("t93 one arrival leaves the other watch", queue.pendingCount(), 1)
	host.arrive(RIDER); queue.drain(player, PID, 93)
	check("t93 reaches its end without another request", #host.ops, 2)
	check("t93 no phantom follow-up", queue.pendingCount(), 0)
	for _, case in ipairs({"human", "closed", "ordinary", "healthy", "embarked", "trader", "refused",
			"departing", "attack", "future", "reserved_end", "war", "city", "late", "detour", "ferry",
			"blocked", "declined", "interrupted", "foreign", "hidden"}) do
		march(case)
		check("t93 no combined request for " .. case, host.units[RIDER].pendingY == 13, false)
	end
	march("changed")
	check("t93 a changed host route is refused at dispatch", ops(RIDER), "")
	check("t93 refreshed quote refusal is recorded",
		(lastEvent("orders") or ""):find("move_waypoint_quote_changed", 1, true) ~= nil, true)
	CivvisSolo, UI.HasSentTurnComplete = oldSolo, oldEnd
	UnitManager.GetUnit, CombatManager = oldGet, oldCombat
	Units, PlayersVisibility[PID] = oldLayer, oldSight
	Map.GetPlotByIndex, config.SoloSeat, config.Hotseat, Game.GetLocalPlayer = ground, oldFlag, oldHot, oldSeat

	for id = 1, 5 do Players[id] = rivals[id] end
	player.GetDiplomacy = diplomacy

	for k, prior in pairs(saved) do config[k] = prior[1] end
	Game.IsVictoryEnabled, PlayerManager.GetAliveMajorIDs = oldVictory, oldMajors
	GameInfo.Units, Map.GetPlotIndex, Map.GetPlotByIndex = oldUnits, oldPlotIndex, oldPlotByIndex
	UnitManager.GetMoveToPathEx, Players[1] = oldPath, oldRival
	reset()
end

-- 11. `StalledOperationRelease` (off everywhere above). With the switch on,
-- a leg the probe marks as a stalled operation takes the early no-op answer at
-- the probe tick instead of waiting out the grace. A walk not in an operation
-- is untouched. The agent binds `cfg` at load, so it is reloaded here.
CivvisControlConfig = { StalledOperationRelease = true }
local releaseChunk = assert(loadfile(here .. "/CivvisControlAgent.lua"))
local releaseRan, releaseErr = pcall(releaseChunk)
assert(releaseRan, "CivvisControlAgent.lua raised on reload: " .. tostring(releaseErr))
local applyOn, queueOn = rawget(_G, "CivvisApplyOrders"), rawget(_G, "CivvisQueue")
rawget(_G, "CivvisResolveActions")()
host.units, host.ops, host.commands, host.refuse, host.contacts = {}, {}, {}, {}, {}
host.governor_requests, host.cities = {}, {}
Game.GetLocalPlayer = function() return PID end
queueOn.reset(7)
host.paths = { [160] = 2, [161] = 2 }
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(unit)
	local n = host.paths[unit.GetID()];
	if n == nil then return nil end
	local plots = {};
	for i = 1, n do plots[i] = i end
	return { plots = plots, turns = { 0, 1 } };
end
host.units[160] = { id = 160, kind = "UNIT_SKIRMISHER", x = 1, y = 1, moves = 2, active_operation = true }
host.units[161] = { id = 161, kind = "UNIT_WARRIOR", x = 4, y = 4, moves = 2 }
applyOn(player, PID, 7, { row(160, "MOVE_TO", 2, 1), row(161, "MOVE_TO", 5, 4) })
for _ = 1, 7 do queueOn.drain(player, PID, 7) end
check("release: nothing is answered before the probe tick", queueOn.pendingCount(), 2)
queueOn.drain(player, PID, 7)
check("release: the stalled operation is answered at the probe tick", queueOn.pendingCount(), 1)
local released = lastEvent("move_noop") or ""
check("release: the answer is the no-op for that unit, at tick 8",
	released:find('"unit":160', 1, true) ~= nil and released:find('"ticks":8', 1, true) ~= nil, true)
check("release: it carries its probe mark", released:find('"stall_probe":8', 1, true) ~= nil, true)
check("release: the mark says it was released",
	(lastEvent("stall_probe") or ""):find('"released":true', 1, true) ~= nil, true)
for _ = 1, 20 do queueOn.drain(player, PID, 7) end
check("release: a walk not in an operation still waits for the grace", queueOn.pendingCount(), 1)
-- The same walk with a follow-up behind it: released at the probe tick too,
-- its follow-up refused by the name the cap gives.
-- civvis-20261115T101703Z t64: a Scout's MOVE_TO then PILLAGE held 7.0 s.
host.units, host.ops = {}, {}
queueOn.reset(7)
LOG = {}
host.paths = { [162] = 2, [163] = 2 }
host.units[162] = { id = 162, kind = "UNIT_SCOUT", x = 1, y = 1, moves = 3, active_operation = true }
host.units[163] = { id = 163, kind = "UNIT_SCOUT", x = 4, y = 4, moves = 3, active_operation = true }
applyOn(player, PID, 7, { row(162, "MOVE_TO", 2, 1), row(162, "PILLAGE"), row(163, "MOVE_TO", 5, 4), row(163, "PILLAGE") })
-- 163 has spent movement since its order: it is walking, not stalled.
host.units[163].moves = 2
for _ = 1, 7 do queueOn.drain(player, PID, 7) end
check("release with a follow-up: nothing before the probe tick", queueOn.pendingCount(), 2)
queueOn.drain(player, PID, 7)
check("release with a follow-up: the stalled one is refused at the probe tick", queueOn.pending[162], nil)
check("release with a follow-up: by the cap's name",
	(lastEvent("queue_follow_up_unlanded") or ""):find('"unit":162', 1, true) ~= nil, true)
check("release with a follow-up: its probe says so",
	(lastEvent("stall_probe") or ""):find('"follow_up":true', 1, true) ~= nil, true)
check("release with a follow-up: the pillage never ran", ops(162), "UNITOPERATION_MOVE_TO")
check("release with a follow-up: a unit that has spent movement is still waited for", queueOn.pending[163] ~= nil, true)
UnitManager.GetMoveToPathEx = nil
Map.GetPlotIndex = nil
host.paths = nil

-- 12. Hotseat, `StalledOperationRelease` on: a pathed walk the host dropped
-- (its unit awake on its origin, NOT in an operation, movement intact) takes
-- the same early no-op at the probe tick. hotseat-20261128T045523Z p4 t32:
-- a Scout's MOVE_TO onto a hostile-held plot, path 4 plots, awake with 3
-- moves, held to the 30-tick grace (6.9 s). A unit that has spent movement,
-- one in an operation, one whose activity cannot be read, and the same walk
-- outside hotseat or without the switch all wait as before.
local function awakeRun(config, resolution)
	CivvisControlConfig = config
	local chunk = assert(loadfile(here .. "/CivvisControlAgent.lua"))
	local ok, err = pcall(chunk)
	assert(ok, "CivvisControlAgent.lua raised on reload: " .. tostring(err))
	local apply, q = rawget(_G, "CivvisApplyOrders"), rawget(_G, "CivvisQueue")
	rawget(_G, "CivvisResolveActions")()
	host.units, host.ops, host.commands, host.refuse, host.contacts = {}, {}, {}, {}, {}
	host.governor_requests, host.cities = {}, {}
	Game.GetLocalPlayer = function() return PID end
	local oldBusy, oldAwake, oldSentry = UI.IsGameCoreBusy, ActivityTypes.ACTIVITY_AWAKE, ActivityTypes.ACTIVITY_SENTRY
	local oldActivity = UnitManager.GetActivityType
	local busyReads, activityReads = 0, 0
	UI.IsGameCoreBusy = function()
		busyReads = busyReads + 1
		if resolution == "unknown_core" then return nil end
		return false
	end
	UnitManager.GetActivityType = function(unit)
		activityReads = activityReads + 1
		return oldActivity(unit)
	end
	ActivityTypes.ACTIVITY_AWAKE, ActivityTypes.ACTIVITY_SENTRY = "awake", "sentry"
	q.reset(7)
	LOG = {}
	host.paths = { [170] = 4, [171] = 4, [172] = 4, [173] = 4 }
	Map.GetPlotIndex = function(x, y) return y * 100 + x end
	UnitManager.GetMoveToPathEx = function(unit, dest)
		local n = host.paths[unit.GetID()];
		if n == nil then return nil end
		local plots = {};
		for i = 1, n do plots[i] = i end
		if resolution ~= "wrong_endpoint" then plots[n] = dest end
		return { plots = plots, turns = { 0, 1 } };
	end
	host.units[170] = { id = 170, kind = "UNIT_SCOUT", x = 1, y = 1, moves = 3, activity = "awake" }
	host.units[171] = { id = 171, kind = "UNIT_SCOUT", x = 4, y = 4, moves = 3, activity = "awake" }
	host.units[172] = { id = 172, kind = "UNIT_SCOUT", x = 7, y = 7, moves = 3 }
	if resolution == "sentry" then host.units[170].activity = "sentry" end
	local candidateOrder = row(170, "MOVE_TO", 2, 1)
	candidateOrder.frame = 3
	apply(player, PID, 7, { candidateOrder, row(171, "MOVE_TO", 5, 4), row(172, "MOVE_TO", 8, 7) })
	-- 171 has spent a move since its order: it is walking, not dropped.
	host.units[171].moves = 2
	for _ = 1, 7 do q.drain(player, PID, 7) end
	local before = q.pending[170] ~= nil
	busyReads, activityReads = 0, 0
	q.drain(player, PID, 7)
	local out = { before = before, after = q.pending[170] ~= nil, spent = q.pending[171] ~= nil,
		unread = q.pending[172] ~= nil, noop = lastEvent("move_noop") or "", probe = lastEvent("stall_probe") or "",
		busy_reads = busyReads, activity_reads = activityReads }
	if resolution == "stepped" then host.units[170].x = 2 end
	if resolution == "spent" then host.units[170].moves = 2 end
	if resolution ~= nil then
		for _ = 9, 30 do q.drain(player, PID, 7) end
	end
	out.observed = 0
	for _, line in ipairs(LOG) do
		local kind = field(line, "kind")
		if kind == "native_idle_move_probe" then
			out.observed = out.observed + 1
			out.native_probe = line
		elseif field(line, "unit") == 170 then
			if kind == "native_idle_move_probe_resolved" then out.resolved = line end
			if kind == "move_noop" then out.native_noop = line end
		end
	end
	UI.IsGameCoreBusy, ActivityTypes.ACTIVITY_AWAKE, ActivityTypes.ACTIVITY_SENTRY = oldBusy, oldAwake, oldSentry
	UnitManager.GetActivityType = oldActivity
	UnitManager.GetMoveToPathEx, Map.GetPlotIndex, host.paths = nil, nil, nil
	return out
end
local awake = awakeRun({ Hotseat = true, StalledOperationRelease = true })
check("awake: nothing answered before the probe tick", awake.before, true)
check("awake: the dropped walk is answered at the probe tick", awake.after, false)
check("awake: with the no-op for that unit, at tick 8",
	awake.noop:find('"unit":170', 1, true) ~= nil and awake.noop:find('"ticks":8', 1, true) ~= nil, true)
check("awake: its probe says released and awake",
	awake.probe:find('"released":true', 1, true) ~= nil and awake.probe:find('"awake":true', 1, true) ~= nil, true)
check("awake: a unit that spent a move is still waited for", awake.spent, true)
check("awake: an activity that cannot be read decides nothing", awake.unread, true)
local ladder = awakeRun({ StalledOperationRelease = true })
check("awake, outside hotseat (the ladder): still waits for the grace", ladder.after, true)
local stock = awakeRun({ Hotseat = true })
check("awake, hotseat without the switch: still waits for the grace", stock.after, true)
check("awake, hotseat release is not a native diagnostic", awake.observed, 0)
check("awake, ordinary ladder play is not a native diagnostic", ladder.observed, 0)
local native = awakeRun({ CivvisDecides = true }, "timeout")
check("awake, native diagnostic: only the unchanged unit with readable idle activity qualifies", native.observed, 1)
check("awake, native diagnostic: records the unit, issuing frame and original probe tick",
	field(native.native_probe, "unit") == 170 and field(native.native_probe, "frame") == 3
		and field(native.native_probe, "tick") == 8, true)
check("awake, native diagnostic: records the host activity", field(native.native_probe, "activity"), "awake")
check("awake, native diagnostic: records that the watch was not released",
	(native.native_probe or ""):find('"released":false', 1, true) ~= nil, true)
check("awake, native diagnostic: leaves the watch pending", native.after, true)
check("awake, native diagnostic: pairs the eventual tick-30 no-op with the original probe",
	field(native.native_noop, "ticks") == 30 and field(native.native_noop, "native_idle_probe") == 8
		and field(native.native_noop, "issued_frame") == 3, true)
check("awake, native diagnostic: does not report a timeout as activity", native.resolved, nil)
local nativeStep = awakeRun({ CivvisDecides = true }, "stepped")
check("awake, native diagnostic: later step resolves the tick-8 probe at tick 9",
	field(nativeStep.resolved, "outcome") == "stepped" and field(nativeStep.resolved, "tick") == 9
		and field(nativeStep.resolved, "probe_tick") == 8 and field(nativeStep.resolved, "frame") == 3, true)
check("awake, native diagnostic: a completed walk has no no-op", nativeStep.native_noop, nil)
local nativeSpend = awakeRun({ CivvisDecides = true }, "spent")
check("awake, native diagnostic: later spend resolves the probe even without a step",
	field(nativeSpend.resolved, "outcome"), "spent")
local nativeOther = awakeRun({ CivvisDecides = true }, "wrong_endpoint")
check("awake, native diagnostic: a path to a different plot is not a candidate", nativeOther.observed, 0)
check("awake, native diagnostic: consumes no additional host idle or activity reads",
	native.busy_reads == nativeOther.busy_reads and native.activity_reads == nativeOther.activity_reads, true)
local nativeUnknown = awakeRun({ CivvisDecides = true }, "unknown_core")
check("awake, native diagnostic: unknown core state does not make an observation", nativeUnknown.observed, 0)
check("awake, native diagnostic: unknown core state retains the existing watch", nativeUnknown.after, true)
local nativeSentry = awakeRun({ CivvisDecides = true }, "sentry")
check("awake, native diagnostic: recognizes native sentry activity", field(nativeSentry.native_probe, "activity"), "sentry")

do
	local apply = rawget(_G, "CivvisApplyOrder")
	host.units[176] = { id = 176, kind = "UNIT_BUILDER", x = 15, y = 9, moves = 2 }
	host.ops = {}
	local planned = row(176, "IMPROVE:IMPROVEMENT_FISHING_BOATS", 17, 4)
	local ok, why = apply(player, PID, planned, 7)
	check("stranded Builder does not improve its old plot", ok, false)
	check("work position refusal has its own reason", why, "builder_work_position_changed")
	check("work position refusal makes no native operation request", ops(176), "")
	local repair = row(176, "REPAIR", 17, 4)
	check("stranded Builder does not repair its old plot", apply(player, PID, repair, 7), false)
	host.units[176].x, host.units[176].y = 17, 4
	check("Builder can repair its intended plot once it arrives", apply(player, PID, repair, 7), true)
	check("the intended repair crosses with a parameterless native call", ops(176), "UNITOPERATION_REPAIR")
	host.ops = {}
	local clean = row(176, "CLEAR_CONTAMINATION", 18, 4)
	check("a Builder short of the contaminated plot does not clean another", apply(player, PID, clean, 7), false)
	host.units[176].x = 18
	check("it cleans the plot it was sent to", apply(player, PID, clean, 7), true)
	check("the cleaning is a parameterless native call", ops(176), "UNITOPERATION_CLEAR_CONTAMINATION")
end

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall order-queue checks passed")
