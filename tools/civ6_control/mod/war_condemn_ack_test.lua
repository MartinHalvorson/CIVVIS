-- Real shipped applyOrders/queue/ledger with an asynchronous native war host.
-- A successful RequestSession is deliberately NOT IsAtWarWith acknowledgement.
-- Run: lua5.1 tools/civ6_control/mod/war_condemn_ack_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, { __index = function() return stub() end,
		__call = function() return stub() end, __newindex = function() end })
end
setmetatable(_G, { __index = function() return stub() end })
local logs = {}
Automation = { Log = function(line) logs[#logs + 1] = line end }
CivvisControlConfig = { Play = false, GreatPeopleUse = false,
	OrderQueueGraceTicks = 3, OrderQueueMaxTicks = 8, StrikePreview = false }
local host = {}
local turn = 77
local PID, ACTOR, TARGET = 0, 1310733, 1835023
local CONDEMN = "UNITCOMMAND_CONDEMN_HERETIC"
local function key(pid, id) return tostring(pid) .. ":" .. tostring(id) end
local function unitObject(u)
	return {
		GetID = function() return u.id end,
		GetComponentID = function() return u.id end,
		GetX = function() return u.x end, GetY = function() return u.y end,
		GetUnitType = function() return u.kind end, GetType = function() return u.kind end,
		GetMovesRemaining = function() return u.moves end,
		GetReligionType = function() return u.religion or -1 end,
		GetDamage = function() return 0 end, GetGreatPerson = function() return nil end,
		GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return 1 end,
		GetAttacksRemaining = function() return 1 end,
	}
end
local function members(pid)
	local list = {}
	for _, u in pairs(host.units) do
		if u.owner == pid then list[#list + 1] = unitObject(u) end
	end
	table.sort(list, function(a, b) return a:GetID() < b:GetID() end)
	local i = 0
	return function()
		i = i + 1
		if list[i] then return i, list[i] end
	end
end
local diplomacy = {
	IsAtWarWith = function(_, other)
		if host.unknown then return nil end
		return host.wars[other] == true
	end,
	IsDiplomaticActionValid = function(_, action)
		return host.allowed and action == "DIPLOACTION_DECLARE_PROTECTORATE_WAR"
	end,
}
local player = setmetatable({
	GetDiplomacy = function() return diplomacy end,
	GetUnits = function() return { Members = function() return members(PID) end } end,
	GetCities = function() return { Members = function() return function() end end } end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	GetScore = function() return 0 end, IsTurnActive = function() return true end,
}, { __index = function() return stub() end })
Players = { [PID] = player }
for _, owner in ipairs({ 1, 3 }) do
	local id = owner
	Players[id] = setmetatable({
		IsMajor = function() return true end, IsAlive = function() return true end,
		GetScore = function() return 0 end,
		GetUnits = function()
			host.enemy_reads = host.enemy_reads + 1
			return { Members = function() return members(id) end }
		end,
	}, { __index = function() return stub() end })
end
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 3 } end,
	GetAliveIDs = function() return { 0, 1, 3 } end }
PlayersVisibility = { [PID] = { IsVisible = function() return host.visible end,
	IsUnitVisible = function() return not host.undetected end } }
Game = { GetLocalPlayer = function() return PID end,
	GetCurrentGameTurn = function() return turn end,
	GetWorldCongress = function()
		if host.resolutions == nil then return nil end
		return { GetResolutions = function() return host.resolutions end }
	end }
Map = { GetPlot = function(x, y)
		local owner = host.owners ~= nil and host.owners[tostring(x) .. "," .. tostring(y)] or nil
		if owner == nil then return nil end
		return { GetOwner = function() return owner end, IsCity = function() return false end }
	end,
	GetPlotDistance = function(x1, y1, x2, y2)
		return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
	end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
UnitCommandTypes = {}
ActivityTypes = { ACTIVITY_OPERATION = "operation" }
CombatManager = { IsAttackChangeWarState = function(actor, x, y)
	local players = host.air_targets[tostring(x) .. "," .. tostring(y)];
	if players == nil then return {}; end
	assert(host.units[key(PID, actor)].kind == "UNIT_BOMBER", "read the assigned aircraft");
	local blocked = {};
	for _, rival in ipairs(players) do
		if not host.wars[rival] or host.stale_air[rival] then blocked[#blocked + 1] = rival; end
	end
	return blocked;
end }
GameInfo = setmetatable({}, { __index = function(_, name)
	if name == "UnitOperations" or name == "UnitCommands" then
		return setmetatable({}, { __index = function(_, action) return { Hash = action } end })
	end
	if name == "Units" then
		return setmetatable({}, { __index = function(_, kind)
			return { UnitType = kind, Combat = kind == "UNIT_WARRIOR" and 20 or 0,
				ReligiousStrength = kind == "UNIT_MISSIONARY" and 100 or 0 }
		end })
	end
	if name == "Resolutions" then
		return {
			WC_RES_WORLD_RELIGION = {
				ResolutionType = "WC_RES_WORLD_RELIGION",
				Effect1Description = "LOC_WORLD_CONGRESS_EMPOWER_RELIGION_DESC",
				Effect2Description = "LOC_WORLD_CONGRESS_BAN_RELIGION_DESC",
			},
		}
	end
	if name == "Religions" then
		return {
			[3] = { Name = "LOC_RELIGION_CATHOLICISM", ReligionType = "RELIGION_CATHOLICISM" },
			[5] = { Name = "LOC_RELIGION_BUDDHISM", ReligionType = "RELIGION_BUDDHISM" },
		}
	end
	return stub()
end })
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[key(pid, id)]
		return u and unitObject(u) or nil
	end,
	GetActivityType = function() return nil end,
	CanStartOperation = function() return true end,
	RequestOperation = function(unit, hash, params)
		host.ops[#host.ops + 1] = { unit = unit:GetID(), verb = hash }
		if hash == "UNITOPERATION_MOVE_TO" then
			local u = host.units[key(PID, unit:GetID())]
			u.pendingX, u.pendingY = params.x, params.y
		end
	end,
	CanStartCommand = function(unit, hash)
		if hash ~= CONDEMN then return false end
		host.condemn_gates = host.condemn_gates + 1
		if host.force_refusal or unit:GetMovesRemaining() <= 0 then return false end
		for _, target in pairs(host.units) do
			local legal = host.wars[target.owner]
				or (host.banned_religion ~= nil and target.religion == host.banned_religion)
			if target.owner ~= PID and legal and target.kind == "UNIT_MISSIONARY"
					and target.x == unit:GetX() and target.y == unit:GetY() then return true end
		end
		return false
	end,
	RequestCommand = function(unit, hash, ...)
		assert(hash == CONDEMN and select("#", ...) == 0, "native condemnation is parameterless")
		host.commands[#host.commands + 1] = { unit = unit:GetID(), verb = hash }
		for k, target in pairs(host.units) do
			local legal = host.wars[target.owner]
				or (host.banned_religion ~= nil and target.religion == host.banned_religion)
			if target.owner ~= PID and legal and target.kind == "UNIT_MISSIONARY"
					and target.x == unit:GetX() and target.y == unit:GetY() then
				host.units[k] = nil
				CivvisLedger.onUnitRemoved(target.owner, target.id)
			end
		end
	end,
}
DiplomacyManager = { RequestSession = function(pid, target, statement)
	assert(pid == PID and target == 3 and statement == "DECLARE_PROTECTORATE_WAR")
	if host.request_throws then error("request failed") end
	host.requests[#host.requests + 1] = target
	if host.synchronous then host.wars[target] = true end
end }
PlayerOperations = { PARAM_PLAYER_ONE = "one", PARAM_PLAYER_TWO = "two" }
assert(loadfile(arg[1] or (here .. "/CivvisControlAgent.lua")))()
local queue = rawget(_G, "CivvisQueue")
local apply = rawget(_G, "CivvisApplyOrders")
local applyOne = rawget(_G, "CivvisApplyOrder")
local settle = rawget(_G, "CivvisSettleTurn")
assert(type(apply) == "function" and type(queue) == "table")
CivvisResolveActions()
local function put(owner, id, kind, x, y, moves, religion)
	host.units[key(owner, id)] = { owner = owner, id = id, kind = kind, x = x, y = y,
		moves = moves or 3, religion = religion }
end
local function reset()
	host.units, host.wars, host.requests, host.ops, host.commands = {}, {}, {}, {}, {}
	host.owners = {}
	host.air_targets, host.stale_air = {}, {}
	host.resolutions, host.banned_religion = nil, nil
	host.allowed, host.visible = true, true
	host.request_throws, host.synchronous, host.force_refusal, host.unknown = false, false, false, false
	host.condemn_gates, host.enemy_reads = 0, 0
	turn = 77
	CivvisControlConfig.OrderQueue = true
	queue.reset(turn)
	CivvisLedger.expected_condemn = {}
	logs = {}
	put(PID, ACTOR, "UNIT_WARRIOR", 4, 19)
	put(3, TARGET, "UNIT_MISSIONARY", 4, 19)
end
local function row(id, verb, x, y) return { kind = "unit", subject = id, verb = verb, x = x, y = y } end
local war = { kind = "war", subject = 3, verb = "DECLARE_PROTECTORATE_WAR" }
local condemn = row(ACTOR, "CONDEMN_HERETIC")
local checks = 0
local function check(name, got, want)
	assert(got == want, name .. ": got " .. tostring(got) .. ", want " .. tostring(want))
	checks = checks + 1
end
local function eventCount(kind)
	local n = 0
	for _, line in ipairs(logs) do
		if line:find('"kind":"' .. kind .. '"', 1, true) then n = n + 1 end
	end
	return n
end
local function drain() return queue.drain(player, PID, turn) end
local function decisionsDone()
	-- Test the actual settleTurn branch without inventing its queue logic or
	-- starting a board export. Only the existing private awaiting fixture changes.
	for i = 1, 100 do
		local name, value = debug.getupvalue(settle, i)
		if name == nil then break end
		if name == "awaiting" then
			value.turn, value.done = turn, true
			CivvisFrames.settled = true
			return
		end
	end
	error("real settleTurn awaiting fixture unavailable")
end

-- Direct condemn: unrelated units proceed; spurious unit events cannot ack war.
reset()
put(PID, 42, "UNIT_WARRIOR", 8, 8)
apply(player, PID, turn, { war, condemn, row(42, "FORTIFY") })
check("one declaration request", #host.requests, 1)
check("unrelated operation runs", #host.ops, 1)
check("no premature condemnation gate", host.condemn_gates, 0)
check("direct condemnation queued", queue.pendingCount(), 1)
drain()
queue.noteUnitEvent(PID, PID, ACTOR)
drain()
check("unit completion cannot acknowledge war", #host.commands, 0)
check("wait event once", eventCount("queue_war_wait"), 1)
host.wars[3] = true
drain()
check("acknowledged condemnation runs once", #host.commands, 1)
check("native target removal witnessed", eventCount("condemn_removed"), 1)
check("queue drains", queue.pendingCount(), 0)
drain()
check("no duplicate command", #host.commands, 1)

-- Move -> condemn waits for BOTH its real destination and the war readback.
reset()
host.units[key(PID, ACTOR)].x = 3
apply(player, PID, turn, { war, row(ACTOR, "MOVE_TO", 4, 19), condemn })
check("opening walk runs without war wait", #host.ops, 1)
drain()
check("no command before arrival", host.condemn_gates, 0)
host.units[key(PID, ACTOR)].x = 4
drain()
check("arrival does not acknowledge war", host.condemn_gates, 0)
host.wars[3] = true
drain()
check("move plus acknowledged condemnation", #host.commands, 1)

reset()
host.synchronous = true
apply(player, PID, turn, { war, condemn })
check("synchronous war adds no queue latency", queue.pendingCount(), 0)
check("synchronous command immediate", #host.commands, 1)
reset()
host.wars[3] = true
apply(player, PID, turn, { condemn })
check("existing war remains immediate", #host.commands, 1)
check("existing war creates no wait", eventCount("queue_war_wait"), 0)

for _, failure in ipairs({ "refused", "throw" }) do
	reset()
	if failure == "refused" then host.allowed = false else host.request_throws = true end
	apply(player, PID, turn, { war, condemn })
	check(failure .. " request creates no dependency", queue.pendingCount(), 0)
	check(failure .. " request cannot issue command", #host.commands, 0)
	check(failure .. " request not recorded", queue.warRequests[3], nil)
end

-- No acknowledgement: bounded named refusal of the whole dependent sequence.
reset()
apply(player, PID, turn, { war, condemn, row(ACTOR, "FORTIFY") })
for _ = 1, 3 do drain() end
check("timeout releases queue", queue.pendingCount(), 0)
check("timeout names all dependent rows", queue.stats.refusals.queue_war_not_acknowledged, 2)
check("timeout issues no dependent command", #host.commands, 0)
check("timeout issues no dependent fortify", #host.ops, 0)
turn = 78
queue.reset(turn)
check("request dependency cannot leak to next turn", queue.warRequests[3], nil)

for _, outcome in ipairs({ "gone", "moved", "no_moves", "native_refused" }) do
	reset()
	apply(player, PID, turn, { war, condemn })
	drain()
	if outcome == "gone" then host.units[key(PID, ACTOR)] = nil
	elseif outcome == "moved" then host.units[key(3, TARGET)].x = 5
	elseif outcome == "no_moves" then host.units[key(PID, ACTOR)].moves = 0; host.wars[3] = true
	else host.force_refusal = true; host.wars[3] = true end
	drain()
	check(outcome .. " releases queue", queue.pendingCount(), 0)
	check(outcome .. " issues no command", #host.commands, 0)
	check(outcome .. " is a refusal", queue.stats.refused, 1)
end

reset()
apply(player, PID, turn, { war, condemn })
host.unknown = true
for _ = 1, 3 do drain() end
check("unknown war readback cannot acknowledge", #host.commands, 0)
check("unknown readback bounded", queue.stats.refusals.queue_war_not_acknowledged, 1)

reset()
host.wars[1] = true
put(1, 91, "UNIT_MISSIONARY", 4, 19)
apply(player, PID, turn, { war, condemn })
check("available existing-war target stays immediate", #host.commands, 1)
check("peace target is not falsely removed", host.units[key(3, TARGET)] ~= nil, true)
check("only actual war removal witnessed", eventCount("condemn_removed"), 1)

reset()
applyOne(player, PID, war, turn)
host.visible = false
host.enemy_reads = 0
check("invisible plot cannot create dependency", queue.condemnWarPending(player, PID, condemn, turn), nil)
check("invisible plot never enumerates enemies", host.enemy_reads, 0)
host.visible = true
host.undetected = true
check("a hidden religious unit creates no dependency", queue.condemnWarPending(player, PID, condemn, turn), nil)
host.undetected = nil
host.units[key(3, TARGET)].kind = "UNIT_WARRIOR"
check("military target cannot create dependency", queue.condemnWarPending(player, PID, condemn, turn), nil)
host.units[key(3, TARGET)].kind = "UNIT_MISSIONARY"
host.units[key(3, TARGET)].x = 5
check("remote target cannot create dependency", queue.condemnWarPending(player, PID, condemn, turn), nil)

reset()
CivvisControlConfig.OrderQueue = false
apply(player, PID, turn, { war, condemn })
check("disabled queue cannot issue premature command", host.condemn_gates, 0)
check("disabled queue remains empty", queue.pendingCount(), 0)
local ok, why = applyOne(player, PID, condemn, turn)
check("direct command respects native dependency", ok, false)
check("direct dependency refusal named", why, "condemn_war_pending")

reset()
apply(player, PID, turn, { war, condemn })
decisionsDone()
check("real settlement holds while war unacknowledged", settle(player, PID, turn), false)
host.wars[3] = true
check("real settlement releases after acknowledgement", settle(player, PID, turn), true)
check("real settlement executes promised command", #host.commands, 1)

reset()
apply(player, PID, turn, { war, condemn })
decisionsDone()
queue.ticks = 8
check("real global cap releases turn", settle(player, PID, turn), true)
check("global cap still releases queue", queue.pendingCount(), 0)
check("global cap remains named", queue.stats.refusals.queue_stalled, 1)
-- A move or strike into the war just declared waits for the war too.
-- civvis-20261115T104756Z t27: three War-Cart MOVE_TO onto plots the
-- declared-on player owned were refused `move_no_path` in the declaration's
-- own frame and the ATTACK on its city behind one was dropped; 100810Z t25:
-- all six moves and strikes of the frame refused.
local SOLDIER = 77
reset()
host.units[key(3, TARGET)] = nil
host.owners["5,19"] = 3
put(3, SOLDIER, "UNIT_WARRIOR", 6, 19)
apply(player, PID, turn, { war, row(ACTOR, "MOVE_TO", 5, 19), row(ACTOR, "ATTACK", 6, 19) })
check("a move into the new enemy's land is not asked of the host yet", #host.ops, 0)
check("it and the strike behind it are queued", queue.pendingCount(), 2)
check("nothing is refused", queue.stats.refused, 0)
drain()
check("still not asked while the war is not on", #host.ops, 0)
check("the wait is on the log once", eventCount("queue_war_wait"), 1)
host.wars[3] = true
drain()
check("the move goes once the war is on", #host.ops, 1)
check("the release is on the log", eventCount("queue_war_wait_released"), 1)
host.units[key(PID, ACTOR)].x = 5
drain()
check("and the strike follows the walk", #host.ops, 2)
check("with nothing refused", queue.stats.refused, 0)

-- A strike at a plot the new enemy's soldier stands on, on land nobody owns.
reset()
host.units[key(3, TARGET)] = nil
put(3, SOLDIER, "UNIT_WARRIOR", 5, 19)
apply(player, PID, turn, { war, row(ACTOR, "ATTACK", 5, 19) })
check("a strike on the new enemy's soldier waits", #host.ops, 0)
host.wars[3] = true
drain()
check("and lands once the war is on", #host.ops, 1)

reset()
host.units[key(3, TARGET)] = nil
put(3, SOLDIER, "UNIT_WARRIOR", 5, 19)
applyOne(player, PID, war, turn)
host.undetected = true
check("an undetected defender creates no war dependency",
	queue.strikeWarPending(player, PID, row(ACTOR, "ATTACK", 5, 19), turn), nil)
host.undetected = nil

-- What does not depend on the new war runs at once, as before.
reset()
host.units[key(3, TARGET)] = nil
host.owners["5,19"] = 1
apply(player, PID, turn, { war, row(ACTOR, "MOVE_TO", 5, 19) })
check("a move onto another player's land does not wait for this war", #host.ops, 1)
reset()
host.units[key(3, TARGET)] = nil
apply(player, PID, turn, { war, row(ACTOR, "MOVE_TO", 5, 19) })
check("a move onto land nobody owns does not wait", #host.ops, 1)
check("no wait is logged for either", eventCount("queue_war_wait"), 0)
reset()
host.units[key(3, TARGET)] = nil
host.owners["5,19"] = 3
host.synchronous = true
apply(player, PID, turn, { war, row(ACTOR, "MOVE_TO", 5, 19) })
check("a war that is on at once adds no wait", #host.ops, 1)
reset()
host.units[key(3, TARGET)] = nil
host.owners["5,19"] = 3
apply(player, PID, turn, { row(ACTOR, "MOVE_TO", 5, 19) })
check("with no declaration this turn nothing waits", #host.ops, 1)

-- A war that never comes on: the order is refused by name at the grace.
reset()
host.units[key(3, TARGET)] = nil
host.owners["5,19"] = 3
apply(player, PID, turn, { war, row(ACTOR, "MOVE_TO", 5, 19) })
for _ = 1, 3 do drain() end
check("an unacknowledged war releases the queue", queue.pendingCount(), 0)
check("by name", queue.stats.refusals.queue_war_not_acknowledged, 1)
check("and the move is never asked of the host", #host.ops, 0)

-- Montezuma T9 t226: three Bombers were held by the requested war, two of
-- them on a third party's plots; a fourth really would draw in that party.
local a, b, c, d = 8650770, 8912924, 8978463, 8585252
local function sorties()
	local count = 0;
	for _, op in ipairs(host.ops) do
		if op.verb == "UNITOPERATION_AIR_ATTACK" then count = count + 1; end
	end
	return count;
end
reset()
for _, id in ipairs({ a, b, c, d }) do put(PID, id, "UNIT_BOMBER", 16, 20, 10); end
host.owners["13,12"], host.owners["17,15"], host.owners["9,9"], host.owners["13,10"] = 1, 3, 1, 1
host.air_targets["13,12"], host.air_targets["17,15"], host.air_targets["9,9"] = { 3 }, { 3 }, { 3 }
host.air_targets["13,10"] = { 1 }
apply(player, PID, turn, { war, row(a, "AIR_ATTACK", 13, 12), row(b, "AIR_ATTACK", 17, 15),
	row(c, "AIR_ATTACK", 9, 9), row(d, "AIR_ATTACK", 13, 10), row(ACTOR, "FORTIFY") })
check("three independent aircraft wait for the requested war", queue.pendingCount(), 3)
check("a third-party sortie is still refused", eventCount("war_refused"), 1)
check("only unrelated fortification issues", #host.ops, 1)
drain()
check("one wait per dependent aircraft", eventCount("queue_war_wait"), 3)
host.wars[3], host.stale_air[3] = true, true
drain()
check("an air gate that still names the rival is not ready", #host.ops, 1)
host.stale_air[3] = nil
drain()
check("all three legal sorties issue on the same turn", #host.ops, 4)
check("all three orders release", eventCount("queue_war_wait_released"), 3)
check("the queue drains", queue.pendingCount(), 0)
for i = 2, 4 do check("released operation is a sortie", host.ops[i].verb, "UNITOPERATION_AIR_ATTACK"); end
drain()
check("no duplicate sortie", #host.ops, 4)

reset()
put(PID, a, "UNIT_BOMBER", 16, 20, 10)
host.air_targets["13,12"] = { 3, 1 }
apply(player, PID, turn, { war, row(a, "AIR_ATTACK", 13, 12) })
check("a mixed dependency still cannot start the unrelated war", eventCount("war_refused"), 1)
check("no wait on a sortie that would independently start another war", queue.pendingCount(), 0)
check("no mixed-party sortie issued", sorties(), 0)

for _, mode in ipairs({ "timeout", "synchronous", "no_request" }) do
	reset()
	put(PID, a, "UNIT_BOMBER", 16, 20, 10)
	host.owners["13,12"] = 3
	host.air_targets["13,12"] = { 3 }
	host.synchronous = mode == "synchronous"
	local rows = { row(a, "AIR_ATTACK", 13, 12) }
	if mode ~= "no_request" then table.insert(rows, 1, war); end
	apply(player, PID, turn, rows)
	check(mode .. " air queue", queue.pendingCount(), mode == "timeout" and 1 or 0)
	check(mode .. " native sortie", sorties(), mode == "synchronous" and 1 or 0)
	check(mode .. " accidental-war guard", eventCount("war_refused"), mode == "no_request" and 1 or 0)
	for _ = 1, 3 do drain(); end
	check(mode .. " queue eventually drains", queue.pendingCount(), 0)
	if mode == "timeout" then
		check("missing air acknowledgement is named", queue.stats.refusals.queue_war_not_acknowledged, 1)
		check("an unacknowledged sortie never issues", sorties(), 0)
	end
end

-- World Religion Option B (`Expansion2_Congress.xml:91,143`): peacetime
-- condemnation of a banned religion must record `expected_condemn` and emit
-- `condemn_removed`, without matching unbanned faiths or Option A.
reset()
host.units[key(3, TARGET)].religion = 3 -- Catholicism
host.banned_religion = 3
host.resolutions = {
	{ Type = "WC_RES_WORLD_RELIGION",
	  ChosenOption = "LOC_WORLD_CONGRESS_BAN_RELIGION_DESC",
	  ChosenThing = "LOC_RELIGION_CATHOLICISM" },
}
apply(player, PID, turn, { condemn })
check("peacetime World Religion B command issues", #host.commands, 1)
check("peacetime World Religion B removal witnessed", eventCount("condemn_removed"), 1)

-- Unbanned faith at peace is not falsely registered by World Religion B.
reset()
host.units[key(3, TARGET)].religion = 5 -- Buddhism (not banned)
host.resolutions = {
	{ Type = "WC_RES_WORLD_RELIGION",
	  ChosenOption = "LOC_WORLD_CONGRESS_BAN_RELIGION_DESC",
	  ChosenThing = "LOC_RELIGION_CATHOLICISM" },
}
CivvisLedger.expectCondemn(player, PID, unitObject(host.units[key(PID, ACTOR)]), turn)
check("unbanned peacetime faith not registered in expected_condemn",
	CivvisLedger.expected_condemn[key(3, TARGET)], nil)

-- World Religion Option A (empower) does not permit peacetime condemnation.
reset()
host.units[key(3, TARGET)].religion = 3
host.resolutions = {
	{ Type = "WC_RES_WORLD_RELIGION",
	  ChosenOption = "LOC_WORLD_CONGRESS_EMPOWER_RELIGION_DESC",
	  ChosenThing = "LOC_RELIGION_CATHOLICISM" },
}
CivvisLedger.expectCondemn(player, PID, unitObject(host.units[key(PID, ACTOR)]), turn)
check("World Religion Option A does not register peacetime target",
	CivvisLedger.expected_condemn[key(3, TARGET)], nil)

-- Also match raw ReligionType string (`RELIGION_CATHOLICISM`) in ChosenThing.
reset()
host.units[key(3, TARGET)].religion = 3
host.banned_religion = 3
host.resolutions = {
	{ Type = "WC_RES_WORLD_RELIGION",
	  ChosenOption = "LOC_WORLD_CONGRESS_BAN_RELIGION_DESC",
	  ChosenThing = "RELIGION_CATHOLICISM" },
}
apply(player, PID, turn, { condemn })
check("World Religion B matches raw ReligionType ChosenThing", eventCount("condemn_removed"), 1)

print("war/condemn acknowledgement: " .. checks .. " assertions passed against real agent/queue/ledger")
