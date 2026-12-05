-- ⚠ lupa's Lua 5.1.5 (the local runner) barriers the CLOSURE in
-- lua_setupvalue, not the shared UpVal; a full collection first leaves
-- nothing marked (see congress_claim_denial_test.lua). Harmless under the
-- real lua5.1 CI runs.
do
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end

-- Run: lua5.1 tools/civ6_control/mod/wc_military_edge_test.lua
-- Military Advisory in a two-major game, opt-in (`WcMilitaryEdge`): B on the
-- class the rival's cast A votes put on top when it is not our own largest,
-- else (no rival A vote) A on our largest, with the fewest votes that carry
-- it (`CivvisWcJoinCast`, choice `edge`). Loads the actual agent.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function() return stub() end })
assert(pcall(assert(loadfile(here .. "/CivvisControlAgent.lua"))))

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print("ok " .. name)
	end
end

local MA = "WC_RES_MILITARY_ADVISORY"
local function cls(name) return "LOC_PROMOTION_CLASS_" .. name .. "_NAME" end
local RECON, MELEE, RANGED, SIEGE, ANTI, LIGHT, HEAVY = cls("RECON"), cls("MELEE"), cls("RANGED"),
	cls("SIEGE"), cls("ANTI_CAVALRY"), cls("LIGHT_CAVALRY"), cls("HEAVY_CAVALRY")
local CLASSES = { RECON, MELEE, RANGED, SIEGE, ANTI, LIGHT, HEAVY }
local function review(selections)
	return { Resolutions = { { Kind = MA, PlayerSelections = selections } } }
end
local function sel(who, option, target, votes)
	return { PlayerID = who, OptionChosen = option, ResolutionTarget = target, Votes = votes }
end
local UNCAST = sel(0, -1, "", 0)
local function costsUpTo(max)
	local costs = { [0] = 0 }
	for k = 1, max - 1 do costs[k] = 2 * (k + 1) * k end
	costs.MaxVotes = max
	return costs
end
local function choose(q)
	q.rtype, q.pid = MA, 0
	q.targets = q.targets or CLASSES
	q.config = q.config or { WcJoinCast = true, WcCarryTie = true, WcMilitaryEdge = true }
	q.costs = q.costs or costsUpTo(12)
	q.majors = q.majors or 2
	q.favor = q.favor or 30
	q.kindOf = function(r) return r.Kind end
	return CivvisWcJoinCast(q)
end
local function at(s) return CLASSES[s] end

-- 1. The duel shape (civvis-t11-20261205T102836Z t95): the rival's one vote
-- is A on Melee, ours A on Recon (the first listed); our army is Ranged and
-- Heavy Cavalry. B on Melee with two votes (4 Favor).
local duel = review({ UNCAST, sel(1, 1, MELEE, 1) })
local army = { [HEAVY] = 3, [RANGED] = 2, [MELEE] = 2 }
local o, s, n, rec = choose({ review = duel, option = 1, selection = 1, votes = 1, unitClasses = army })
check("duel: B", o, 2)
check("duel: on Melee", at(s), MELEE)
check("duel: two votes", n, 2)
check("duel: an edge", rec.choice, "edge")
check("duel: the rival's class", rec.edge_threat, MELEE)
check("duel: our largest", rec.edge_top, HEAVY)
check("duel: 4 Favor", rec.edge_price, 4)
check("duel: what it was", rec.before_option .. "/" .. rec.before_target .. "/" .. rec.before_votes, "1/" .. RECON .. "/1")

-- 2. The rival's class is also our largest: stands (the carry below it
-- still buys the Recon tie as before).
o, s, n, rec = choose({ review = duel, option = 1, selection = 1, votes = 1,
	unitClasses = { [MELEE] = 7, [RANGED] = 4 } })
check("shared class: no edge", rec.choice ~= "edge", true)
check("shared class: the tie is carried", rec.choice, "carry")
-- ... and equal counts stand too.
o, s, n, rec = choose({ review = duel, option = 1, selection = 1, votes = 1,
	unitClasses = { [MELEE] = 4, [RANGED] = 4 } })
check("equal counts: no edge", rec.choice ~= "edge", true)

-- 3. No rival A vote (the rival votes B on Siege): A on our largest class
-- (Ranged), which needs more A votes than the rival's B: two.
o, s, n, rec = choose({ review = review({ UNCAST, sel(1, 2, SIEGE, 1) }), option = 1, selection = 1,
	votes = 1, unitClasses = { [RANGED] = 4, [MELEE] = 1 } })
check("no rival A: A", o, 1)
check("no rival A: on Ranged", at(s), RANGED)
check("no rival A: two votes", n, 2)

-- 4. A rival that bought five votes for A on Melee: six B votes (60 Favor)
-- are over the 40 cap: stands, recorded.
o, s, n, rec = choose({ review = review({ UNCAST, sel(1, 1, MELEE, 5) }), option = 1, selection = 1,
	votes = 1, unitClasses = army, favor = 200 })
check("five rival votes: no edge", rec.choice ~= "edge", true)
check("five rival votes: why", rec.edge_why, "edge_unaffordable")
check("five rival votes: the price it would be", rec.edge_price, 60)
-- ... a higher cap pays it.
o, s, n, rec = choose({ review = review({ UNCAST, sel(1, 1, MELEE, 5) }), option = 1, selection = 1,
	votes = 1, unitClasses = army, favor = 200,
	config = { WcMilitaryEdge = true, WcMilitaryEdgeMaxFavor = 60 } })
check("cap 60: six votes", n, 6)
-- ... and a bank of 3 cannot pay the two votes.
o, s, n, rec = choose({ review = duel, option = 1, selection = 1, votes = 1, unitClasses = army, favor = 3 })
check("short bank: no edge", rec.choice ~= "edge", true)
check("short bank: why", rec.edge_why, "edge_unaffordable")

-- 5. Six majors: untouched by the edge.
o, s, n, rec = choose({ review = duel, option = 1, selection = 1, votes = 1, unitClasses = army, majors = 6 })
check("six majors: no edge", rec.choice ~= "edge", true)
check("six majors: no reading", rec.edge_threat, nil)

-- 6. Unarmed: recorded as what it would cast; the ballot decides as before.
o, s, n, rec = choose({ review = duel, option = 1, selection = 1, votes = 1, unitClasses = army,
	config = { WcCarryTie = true } })
check("unarmed: would", rec.edge, "would")
check("unarmed: the carry as before", rec.choice, "carry")

-- 7. Already B on Melee with exactly two: stands.
o, s, n, rec = choose({ review = duel, option = 2, selection = 2, votes = 2, unitClasses = army })
check("already: stands", o, nil)
check("already: why", rec.why, "already")

-- 8. Other resolutions are untouched.
o, s, n, rec = CivvisWcJoinCast({ rtype = "WC_RES_PATRONAGE", pid = 0, targets = CLASSES,
	review = { Resolutions = { { Kind = "WC_RES_PATRONAGE", PlayerSelections = { UNCAST, sel(1, 1, MELEE, 1) } } } },
	option = 1, selection = 1, votes = 1, config = { WcMilitaryEdge = true }, costs = costsUpTo(12),
	favor = 30, majors = 2, unitClasses = army, kindOf = function(r) return r.Kind end })
check("patronage: no edge", rec.choice ~= "edge", true)

-- 9. The class counter: combat units by class, keyed like the targets.
local counted = nil
do
	local savedPlayers, savedInfo = Players, GameInfo
	local rows = { [1] = { PromotionClass = "PROMOTION_CLASS_RANGED" },
		[2] = { PromotionClass = "PROMOTION_CLASS_MELEE" }, [3] = { PromotionClass = "PROMOTION_CLASS_RECON" } }
	GameInfo = { Units = setmetatable({}, { __index = function(_, k) return rows[k] end }) }
	local function u(kind, combat, ranged) return { GetCombat = function() return combat end,
		GetRangedCombat = function() return ranged end, GetType = function() return kind end } end
	local list = { u(1, 15, 25), u(1, 15, 25), u(2, 36, 0), u(3, 0, 0) }
	Players = { [0] = { GetUnits = function() return { Members = function()
		local i = 0
		return function() i = i + 1; if list[i] then return i, list[i] end end
	end } end } }
	counted = CivvisOwnUnitClasses(0)
	Players, GameInfo = savedPlayers, savedInfo
end
check("counter: two Ranged", counted[RANGED], 2)
check("counter: one Melee", counted[MELEE], 1)
check("counter: a unit with no strength is not counted", counted[RECON], nil)

-- 10. The real ballot: a two-major game, the rival's one vote A on Melee,
-- our army three Ranged and one Melee.
local function upvalue(fn, key)
	for i = 1, 200 do
		local name, value = debug.getupvalue(fn, i)
		if name == nil then break end
		if name == key then return value end
	end
	error("missing upvalue " .. key)
end
local tick = upvalue(CivvisQueue.onUiPulse, "tick")
local config = { Play = true, CivvisDecides = false, CounterResolutions = false,
	VictoryLane = "domination", ScienceCongressRacer = false }
for i = 1, 200 do
	local name = debug.getupvalue(tick, i)
	if name == nil then break end
	if name == "cfg" then debug.setupvalue(tick, i, config) break end
end
local hooks = {}
Events = setmetatable({ WorldCongressStage1 = { Add = function(fn) hooks.stage = fn end } },
	{ __index = function() return stub() end })
LuaEvents = setmetatable({ CivvisCongressBallot = { Add = function(fn) hooks.popup = fn end } },
	{ __index = function() return stub() end })
Automation = { Log = function() end }
local bank = 60
local function hostCosts(favor)
	local costs = { [0] = 0, [1] = 4 }
	local max = 1
	while 2 * (max + 1) * max <= favor do max = max + 1 end
	for k = 1, max do costs[k] = 2 * (k + 1) * k end
	costs.MaxVotes = max
	return costs
end
local liveReview = nil
local wc = {
	GetVotesandFavorCost = function() return hostCosts(bank) end,
	GetResolutions = function()
		return { Stage = 2147483647,
			{ Type = MA, TargetType = "UnitPromotionClassType", PossibleTargets = CLASSES } }
	end,
	GetReview = function() return liveReview end,
}
Game = {
	GetLocalPlayer = function() return 0 end,
	GetCurrentGameTurn = function() return 152 end,
	GetCurrentTurnSegment = function() return "TURNSEG_WORLDCONGRESS_1" end,
	GetWorldCongress = function() return wc end,
}
DB = { MakeHash = function(name) return name end }
Players = { [0] = {
	IsTurnActive = function() return false end,
	GetFavor = function() return bank end,
	GetFavorEnteringCongress = function() return bank end,
	GetStats = function() return { GetDiplomaticVictoryPoints = function() return 12 end } end,
	GetScore = function() return 900 end,
} }
for id = 1, 4 do
	Players[id] = {
		GetStats = function() return { GetDiplomaticVictoryPoints = function() return 6 end } end,
		GetScore = function() return 800 + id end,
		GetFavor = function() return 0 end,
		GetFavorEnteringCongress = function() return 20 end,
	}
end
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1 } end }
local unitRows = { [1] = { PromotionClass = "PROMOTION_CLASS_RANGED" }, [2] = { PromotionClass = "PROMOTION_CLASS_MELEE" } }
GameInfo = { Resolutions = { [MA] = { ResolutionType = MA, Hash = 9 } },
	Units = setmetatable({}, { __index = function(_, k) return unitRows[k] end }) }
local function unit(kind) return { GetCombat = function() return 20 end,
	GetRangedCombat = function() return kind == 1 and 25 or 0 end, GetType = function() return kind end } end
local army = { unit(1), unit(1), unit(1), unit(2) }
Players[0].GetUnits = function() return { Members = function()
	local i = 0
	return function() i = i + 1; if army[i] then return i, army[i] end end
end } end
PlayerOperations = {
	PARAM_RESOLUTION_TYPE = "type", PARAM_WORLD_CONGRESS_VOTES = "votes",
	PARAM_RESOLUTION_OPTION = "option", PARAM_RESOLUTION_SELECTION = "selection",
	WORLD_CONGRESS_RESOLUTION_VOTE = "vote", WORLD_CONGRESS_SUBMIT_TURN = "submit",
}
local requests = {}
UI = { RequestPlayerOperation = function(pid, operation, params)
	if operation == "vote" then requests[#requests + 1] = params end
end }
local contexts = {}
local context = CivvisCongressChoiceContext
CivvisCongressChoiceContext = function(...)
	local row = context(...)
	contexts[#contexts + 1] = row
	return row
end
tick()
local vote = upvalue(upvalue(hooks.popup, "castBallot"), "voteWorldCongress")
local function run()
	requests, contexts = {}, {}
	liveReview = { Resolutions = { { Type = MA, PlayerSelections = {
		sel(0, -1, "", 0), sel(1, 1, MELEE, 1) } } } }
	local _, spent = vote(0)
	return requests[1], contexts[1], spent
end
local before, row, spentBefore = run()
check("unarmed: not B on Melee", before.option == 2 and CLASSES[before.selection + 1] == MELEE, false)
check("unarmed: would", row.wc_cast_join and row.wc_cast_join.edge, "would")
check("unarmed: the rival's class read", row.wc_cast_join and row.wc_cast_join.edge_threat, MELEE)
check("unarmed: our largest read", row.wc_cast_join and row.wc_cast_join.edge_top, RANGED)
config.WcMilitaryEdge = true
local after, row2, spentAfter = run()
check("armed: B", after.option, 2)
check("armed: on Melee", CLASSES[after.selection + 1], MELEE)
check("armed: two votes", after.votes, 2)
check("armed: recorded as an edge", row2.wc_cast_join and row2.wc_cast_join.choice, "edge")
check("armed: the request carries the votes", row2.requested.votes, 2)
check("armed: 4 Favor more than before", spentAfter - spentBefore, 4)

if failures > 0 then
	print(failures .. " failure(s)")
	os.exit(1)
end
print("wc military edge: all ok")
