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

-- Run: lua5.1 tools/civ6_control/mod/dv_join_cast_test.lua
-- The Diplomatic Victory resolution, opt-in (`DvJoinCast`): the review already
-- carries the rivals' cast votes at our ballot, so our vote moves onto the
-- option and target they carry with it -- the same +/-2 to the same target,
-- the fewest of our votes, and the point a matching vote earns
-- (`CivvisWcJoinCast` with `dv`). Loads the actual agent.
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

local DV = "WC_RES_DIPLOVICTORY"
local function review(selections)
	return { Resolutions = { { Kind = DV, PlayerSelections = selections } } }
end
local function sel(who, option, target, votes)
	return { PlayerID = who, OptionChosen = option, ResolutionTarget = target, Votes = votes }
end
local UNCAST = sel(0, -1, "", 0)
local PLAYERS = { 0, 1, 2, 3, 4, 5 }
local function choose(q)
	q.rtype, q.pid, q.dv = DV, 0, q.dv == nil and true or q.dv
	q.targets = q.targets or PLAYERS
	q.config = q.config or { DvJoinCast = true }
	q.kindOf = function(r) return r.Kind end
	return CivvisWcJoinCast(q)
end
-- Targets are 1-based selections into PLAYERS: player p is selection p + 1.

-- 1. A free B vote on rival 4 while A carries rival 5 (civvis-t11-
-- 20261205T010743Z t112 in shape: A 26 against B 1).
local freeVote = review({ UNCAST, sel(1, 1, "5", 5), sel(2, 1, "5", 3), sel(3, 1, "3", 7),
	sel(4, 1, "1", 5), sel(5, 1, "1", 6) })
local o, s, n, rec = choose({ review = freeVote, option = 2, selection = 5, votes = 1 })
check("free vote: A carries the session", o, 1)
check("free vote: on player 1, the A voters' first (11 against 8 and 7)", PLAYERS[s], 1)
check("free vote: one vote", n, 1)
check("free vote: a join", rec.choice, "join")
check("free vote: the Diplomatic Victory row is marked", rec.dv, true)

-- 2. Without `dv` the Diplomatic Victory resolution is never touched, armed
-- or not, and `WcJoinCast` alone does not arm it.
o, s, n, rec = choose({ review = freeVote, option = 2, selection = 5, votes = 1, dv = false,
	config = { WcJoinCast = true, DvJoinCast = true } })
check("no dv: untouched", o, nil)
check("no dv: no record", rec, nil)
o, s, n, rec = choose({ review = freeVote, option = 2, selection = 5, votes = 1,
	config = { WcJoinCast = true } })
check("WcJoinCast alone: unarmed here", rec.armed, false)
check("WcJoinCast alone: the vote stands", o, nil)
check("WcJoinCast alone: what it would cast", rec.would, "join")

-- 3. A brace (B on us) while A carries rival 2 (20261204T134549Z t172: A 41
-- against B 12): the B on us loses anyway, so the vote joins A on rival 2.
local brace = review({ UNCAST, sel(1, 2, "0", 11), sel(2, 1, "2", 16), sel(3, 1, "3", 11),
	sel(4, 1, "2", 7), sel(5, 1, "4", 7) })
o, s, n, rec = choose({ review = brace, option = 2, selection = 1, votes = 1 })
check("brace: A", o, 1)
check("brace: on rival 2", PLAYERS[s], 2)
check("brace: one vote", n, 1)

-- 4. A claim of twelve bought votes that loses to option B (20261205T065838Z
-- t152: B 19 on player 3, A 18 with our twelve): the vote joins B on player 3
-- with the free vote, eleven bought votes back.
local lostToB = review({ UNCAST, sel(1, 2, "3", 9), sel(2, 2, "3", 10), sel(3, 1, "3", 4),
	sel(4, 1, "4", 1), sel(5, 1, "5", 1) })
o, s, n, rec = choose({ review = lostToB, option = 1, selection = 1, votes = 12 })
check("lost to B: B", o, 2)
check("lost to B: on player 3", PLAYERS[s], 3)
check("lost to B: the free vote", n, 1)
check("lost to B: before was twelve", rec.before_votes, 12)

-- 5. A claim of nine that loses to rival 2's A block of twelve (20261204T163641Z
-- t132): the free vote on A for rival 2.
local lostToA = review({ UNCAST, sel(1, 1, "4", 6), sel(2, 1, "2", 7), sel(3, 1, "2", 5),
	sel(4, 1, "4", 5), sel(5, 1, "1", 3) })
o, s, n, rec = choose({ review = lostToA, option = 1, selection = 1, votes = 9 })
check("lost claim: A", o, 1)
check("lost claim: on rival 2", PLAYERS[s], 2)
check("lost claim: one vote", n, 1)

-- 6. A claim that wins stands, with its votes (none trimmed).
o, s, n, rec = choose({ review = lostToA, option = 1, selection = 1, votes = 13 })
check("winning claim: stands", o, nil)
check("winning claim: already", rec.why, "already")

-- 7. A tie (our votes included) stands: 12 against 12 on A.
o, s, n, rec = choose({ review = lostToA, option = 1, selection = 1, votes = 12 })
check("tie: stands", o, nil)
check("tie: why", rec.why, "tie")

-- 8. A rival row the review shows uncast is counted (observed, not a stand).
local oneUncast = review({ UNCAST, sel(1, -1, "", 0), sel(2, 1, "2", 7), sel(3, 1, "2", 5),
	sel(4, 1, "4", 5), sel(5, 1, "1", 3) })
o, s, n, rec = choose({ review = oneUncast, option = 2, selection = 3, votes = 1 })
check("uncast rival: recorded", rec.rival_uncast, 1)
check("uncast rival: four rivals voted", rec.rival_voters, 4)
check("uncast rival: still joins A on rival 2", PLAYERS[s or 1], 2)

-- 9. The real ballot (the harness of dv_join_winner_test.lua): a Science seat
-- racing the Congress, the Diplomatic Victory resolution alone; the rivals
-- carry A on player 2 by a wide block.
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
	VictoryLane = "science", ScienceCongressRacer = true }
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
local bank = 0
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
			{ Type = DV, TargetType = "PlayerType", PossibleTargets = { 0, 1, 2, 3, 4 } } }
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
		GetStats = function() return { GetDiplomaticVictoryPoints = function() return id + 4 end } end,
		GetScore = function() return 800 + id end,
		GetFavor = function() return 0 end,
		GetFavorEnteringCongress = function() return 20 end,
	}
end
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4 } end }
GameInfo = { Resolutions = { [DV] = { ResolutionType = DV, Hash = 1 } } }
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
local tally = upvalue(vote, "envoyTally")
local function run(withReview)
	requests, contexts = {}, {}
	tally.wc_rival_block, tally.wc_rival_block_prev, tally.wc_review_favor = nil, nil, nil
	liveReview = withReview and { Resolutions = { { Type = DV, PlayerSelections = {
		sel(0, -1, "", 0), sel(1, 1, "2", 4), sel(2, 1, "2", 6), sel(3, 1, "3", 3), sel(4, 1, "4", 2) } } } } or nil
	local _, spent, _, _, _, _, mode = vote(0)
	return requests[1], contexts[1], spent, mode
end
local before, row, spentBefore, modeBefore = run(true)
local beforeTarget = before and ({ 0, 1, 2, 3, 4 })[before.selection + 1]
check("unarmed: the ballot does not already vote A on player 2",
	before.option == 1 and beforeTarget == 2, false)
check("unarmed: the reading is recorded", row.wc_cast_join and row.wc_cast_join.would, "join")
check("unarmed: on the Diplomatic Victory row", row.wc_cast_join and row.wc_cast_join.dv, true)
check("unarmed: no choice", row.wc_cast_join and row.wc_cast_join.choice, nil)
config.DvJoinCast = true
local after, row2, spentAfter, modeAfter = run(true)
check("armed: A", after.option, 1)
check("armed: on player 2, whom the rivals carry", ({ 0, 1, 2, 3, 4 })[after.selection + 1], 2)
check("armed: the free vote", after.votes, 1)
check("armed: recorded as a join", row2.wc_cast_join and row2.wc_cast_join.choice, "join")
check("armed: the mode reads cast_join", row2.requested.diplomatic_resolution_mode, "cast_join")
check("armed: the ballot returns that mode", modeAfter, "cast_join")
check("armed: spends no more than before", spentAfter <= spentBefore, true)
local none = run(false)
check("armed, no review: the ballot votes as before",
	none.option .. "/" .. none.selection, before.option .. "/" .. before.selection)

if failures > 0 then
	print(failures .. " failure(s)")
	os.exit(1)
end
print("dv join cast: all ok")
