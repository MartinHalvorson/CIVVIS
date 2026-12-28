-- A crossing into Samarkand on turn 112. The Operation receipt arrives
-- before the game gives the player the open border. Use the shipped queue.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, {
		__index = function() return stub() end, __call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function() return stub() end })
local host, seat, minor, turn = {}, 1, 2, 112
local errors = {}
CivvisControlConfig = { Play = true, CivvisDecides = false, OrderQueue = true, OrderQueueGraceTicks = 9 }
Automation = { Log = function(line)
	host[#host + 1] = line
	if line:find('"kind":"agent_error"', 1, true) or line:find('"kind":"order_threw"', 1, true) then
		errors[#errors + 1] = line
	end
end }
Game = { GetLocalPlayer = function() return seat end, GetCurrentGameTurn = function() return turn end }
GameInfo = setmetatable({}, { __index = function(_, k)
	if k == "UnitOperations" or k == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	if k == "Units" then return { UNIT_WARRIOR = { UnitType = "UNIT_WARRIOR", Combat = 20, RangedCombat = 0 } } end
	return stub()
end })
GameInfo.DistrictReplaces = function() return function() return nil end end
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
UnitCommandTypes = {}
PlayerOperations = { PARAM_PLAYER_ONE = "to", GIVE_INFLUENCE_TOKEN = 5 }
UI = {
	GetElapsedTime = function() return 0 end, IsGameCoreBusy = function() return false end,
	RequestPlayerOperation = function(pid, op, params)
		assert(pid == seat and op == 5 and params.to == minor)
		host.sent = host.sent + 1
	end,
}
local function actor(id, x)
	return {
		GetID = function() return id end, GetOwner = function() return seat end,
		GetX = function() return x end, GetY = function() return 9 end,
		GetGreatPerson = function() return nil end, GetMaxMoves = function() return 2 end,
		GetComponentID = function() return {id = id, playerID = seat} end,
		GetMovesRemaining = function() return 2 end,
		GetType = function() return "UNIT_WARRIOR" end, GetUnitType = function() return "UNIT_WARRIOR" end,
		GetFormationUnitCount = function() return 1 end, GetDamage = function() return 0 end,
		GetFortifyTurns = function() return 0 end,
	}
end
UnitManager = {
	GetUnit = function(pid, id) return pid == seat and host.units[id] or nil end,
	GetQueuedDestination = function() return nil end, GetActivityType = function() return -1 end,
	CanStartOperation = function() return true end,
	GetMoveToPathEx = function(_, target)
		if target == 15 and not host.open then return { plots = { 14 }, turns = { 1 } } end
		return { plots = { target - 1, target }, turns = { 1, 1 } }
	end,
	RequestOperation = function(unit, op, params)
		assert(op == "UNITOPERATION_MOVE_TO" and params.y == 9)
		assert(params.x ~= 15 or host.open, "never send before the game opens the route")
		table.insert(host.moves, unit:GetID())
	end,
}
Map = {
	GetAdjacentPlot = function() return nil end,
	GetPlotDistance = function(x, _, dest) return math.abs(dest - x) end,
	GetPlotIndex = function(x) return x end,
	GetPlot = function(x)
		return { GetOwner = function()
			if not host.visible then host.unseen = true end
			return x == 15 and host.owner or -1
		end }
	end,
}
PlayersVisibility = { [seat] = {
	IsVisible = function() return host.visible end, IsRevealed = function() return host.visible end,
} }
local player = {
	GetScore = function() return 150 end,
	GetTreasury = function() return { GetGoldBalance = function() return 100 end } end,
	GetInfluence = function() return {
		GetTokensToGive = function() return 2 end, CanGiveInfluence = function() return host.allowed end,
		CanGiveTokensToPlayer = function(_, id) return id == minor end,
	} end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetUnits = function() return { Members = function() return pairs(host.units) end } end,
	GetCities = function() return { Members = function() return pairs({}) end } end,
	IsTurnActive = function() return true end,
}
Players = { [seat] = player, [minor] = { IsBarbarian = function() return false end } }
PlayerManager = { GetAliveIDs = function() return {seat, minor} end, GetAliveMajorIDs = function() return {seat} end }
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
CivvisControlConfig.CivvisDecides = true
assert(rawget(_G, "CivvisResolveActions"))()
local queue, apply = assert(rawget(_G, "CivvisQueue")), assert(rawget(_G, "CivvisApplyOrders"))
local function onward() return {kind = "unit", subject = 7, verb = "MOVE_TO", x = 16, y = 9} end
local function reset()
	host = { open = false, allowed = true, visible = true, owner = minor, sent = 0,
		moves = {}, units = { [7] = actor(7, 14), [8] = actor(8, 5) } }
	queue.reset(turn)
end
local function give() return {kind = "envoy", subject = minor, verb = "GIVE_INFLUENCE_TOKEN"} end
local function move(id) return {kind = "unit", subject = id, verb = "MOVE_TO", x = id == 7 and 15 or 6, y = 9} end
local function play()
	apply(player, seat, turn, {give(), give(), move(7), move(8)})
end
local function saw(kind)
	for _, line in ipairs(host) do if line:find('"kind":"' .. kind .. '"', 1, true) then return true end end
end
reset()
play()
assert(host.sent == 2 and host.moves[1] == 8 and #host.moves == 1, "envoys and unrelated units must proceed")
assert(queue.pending[7] and saw("queue_envoy_wait"), "refused an order while envoys were in flight")
queue.drain(player, seat, turn)
assert(#host.moves == 1 and queue.pending[7], "one tick is no acknowledgement")
host.open = true
queue.drain(player, seat, turn)
assert(host.moves[2] == 7 and #host.moves == 2 and host.sent == 2, "expected one crossing and no duplicate envoy")
assert(saw("queue_envoy_released"))

-- Preserve the order behind the crossing. It cannot run until the first step lands.
reset()
apply(player, seat, turn, {give(), move(7), onward()})
assert(#host.moves == 0 and #queue.pending[7].rows == 2)
host.open = true
queue.drain(player, seat, turn)
assert(#host.moves == 1, "sent the tail before the crossing landed")
host.units[7] = actor(7, 15)
for _ = 1, 3 do queue.drain(player, seat, turn) end
assert(#host.moves == 2 and host.sent == 1, "lost a reachable follow-up")
reset()
apply(player, seat, turn, {give(), give(), move(7), onward(), move(8)})
for _ = 1, 14 do queue.drain(player, seat, turn) end
assert(not queue.pending[7] and #host.moves == 1 and host.sent == 2, "a closed border cannot hang the seat")

for _, change in ipairs({ "owner", "visible", "allowed" }) do
	reset()
	host[change] = change == "owner" and 3 or false
	play()
	assert(not saw("queue_envoy_wait"), "must leave an unrelated crossing alone")
end
reset()
host.open = true
play()
assert(#host.moves == 2 and host.moves[1] == 7 and not saw("queue_envoy_wait"), "existing access stays immediate")
reset()
apply(player, seat, turn, {give()})
apply(player, seat, turn, {move(7)})
assert(not saw("queue_envoy_wait"), "an old request cannot defer a new frame")
reset()
host.visible = false
assert(queue.envoyBorder(seat, 7, move(7), {[minor] = true}) == nil)
assert(not host.unseen, "looked up an owner through fog")
assert(#errors == 0, errors[1])
print("City-state crossings wait only for the relevant envoy request")
