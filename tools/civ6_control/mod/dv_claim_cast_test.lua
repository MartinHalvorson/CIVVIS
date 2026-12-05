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

-- Run: lua5.1 tools/civ6_control/mod/dv_claim_cast_test.lua
-- The Diplomatic Victory claim, opt-in (`DvClaimCast`): the review already
-- carries the rivals' cast votes at our ballot, so the fewest of our votes
-- that put option A on us at the top is known exactly; when the bank pays
-- it the vote is that claim (`CivvisWcJoinCast` with `dv`, choice `claim`).
-- Loads the actual agent.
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
-- The Online host table: costs[k] is the price of k + 1 votes, 2k(k + 1).
local function costsUpTo(max)
	local costs = { [0] = 0 }
	for k = 1, max - 1 do costs[k] = 2 * (k + 1) * k end
	costs.MaxVotes = max
	return costs
end
local function choose(q)
	q.rtype, q.pid, q.dv = DV, 0, q.dv == nil and true or q.dv
	q.targets = q.targets or PLAYERS
	q.config = q.config or { DvJoinCast = true, DvClaimCast = true }
	q.costs = q.costs or costsUpTo(20)
	q.kindOf = function(r) return r.Kind end
	return CivvisWcJoinCast(q)
end
-- Targets are 1-based selections into PLAYERS: player p is selection p + 1.
-- `favor` is what the bank holds after this row's ballot paid for its votes.

-- 1. A brace while option B passes on us (civvis-t11-20261205T075740Z t173:
-- B 21 on us, A 9 on rival 5; 522 Favor left): thirteen votes carry A (22
-- against 21) and put us over rival 5's nine. +3 instead of -1.
local gang = review({ UNCAST, sel(1, 2, "0", 5), sel(2, 2, "0", 7), sel(3, 2, "0", 1),
	sel(4, 2, "0", 8), sel(5, 1, "5", 9) })
local o, s, n, rec = choose({ review = gang, option = 2, selection = 1, votes = 1, favor = 522 })
check("gang: A", o, 1)
check("gang: on us", PLAYERS[s], 0)
check("gang: thirteen votes", n, 13)
check("gang: a claim", rec.choice, "claim")
check("gang: its price, 2*12*13", rec.claim_price, 312)
check("gang: the claim's votes recorded", rec.claim_votes, 13)
check("gang: what it was", rec.before_option .. "/" .. rec.before_target .. "/" .. rec.before_votes, "2/0/1")

-- 2. A brace while A carries rival 5 (20261205T003134Z t172: rivals A 21, B 9
-- on us; 186 Favor): nine votes top rival 5's eight. 144 Favor.
local braceA = review({ UNCAST, sel(1, 1, "1", 5), sel(2, 1, "2", 1), sel(3, 2, "0", 9),
	sel(4, 1, "4", 7), sel(5, 1, "5", 8) })
o, s, n, rec = choose({ review = braceA, option = 2, selection = 1, votes = 1, favor = 186 })
check("brace A: A on us", o == 1 and PLAYERS[s] == 0, true)
check("brace A: nine votes", n, 9)
check("brace A: 144 Favor", rec.claim_price, 144)

-- 3. A redirect of five bought votes onto rival 4 (20261205T032806Z t152: 81
-- Favor left after them): six votes top rival 1's five; the five already paid
-- (40) count toward the 60.
local redirect = review({ UNCAST, sel(1, 1, "1", 5), sel(2, 1, "2", 1), sel(3, 1, "3", 3),
	sel(4, 1, "4", 2), sel(5, 1, "5", 2) })
o, s, n, rec = choose({ review = redirect, option = 1, selection = 5, votes = 5, favor = 81 })
check("redirect: A on us", o == 1 and PLAYERS[s] == 0, true)
check("redirect: six votes", n, 6)
-- ... and with 19 Favor left (59 in all) it cannot: the join stands as before.
o, s, n, rec = choose({ review = redirect, option = 1, selection = 5, votes = 5, favor = 19 })
check("redirect, short: unaffordable", rec.claim_why, "claim_unaffordable")
check("redirect, short: the ballot's vote already matches", rec.why, "already")
check("redirect, short: stands", o, nil)

-- 4. A won claim that bought more than it needed (20261204T234201Z t113: seven
-- votes against rival 5's five): trimmed to six, 24 Favor back.
local won = review({ UNCAST, sel(1, 1, "1", 1), sel(2, 1, "2", 4), sel(3, 1, "3", 1),
	sel(4, 1, "4", 4), sel(5, 1, "5", 5) })
o, s, n, rec = choose({ review = won, option = 1, selection = 1, votes = 7, favor = 125 })
check("trim: A on us", o == 1 and PLAYERS[s] == 0, true)
check("trim: six", n, 6)
-- Exactly enough stands.
o, s, n, rec = choose({ review = won, option = 1, selection = 1, votes = 6, favor = 149 })
check("exact: stands", o, nil)
check("exact: already", rec.why, "already")
check("exact: not a claim", rec.choice, nil)

-- 5. Option B passing on a RIVAL stands: a claim would lift that rival's -2.
local denial = review({ UNCAST, sel(1, 2, "3", 9), sel(2, 2, "3", 10), sel(3, 1, "3", 4),
	sel(4, 1, "4", 1), sel(5, 1, "5", 1) })
o, s, n, rec = choose({ review = denial, option = 2, selection = 4, votes = 1, favor = 900 })
check("denial: stands", o, nil)
check("denial: why", rec.claim_why, "denial_passing")
check("denial: the vote already matches", rec.why, "already")

-- 6. A rival row still uncast: no claim (a late vote could outbid it); the
-- join below still reads the cast rows.
local late = review({ UNCAST, sel(1, -1, "", 0), sel(2, 1, "2", 4), sel(3, 1, "3", 1),
	sel(4, 1, "4", 4), sel(5, 1, "5", 5) })
o, s, n, rec = choose({ review = late, option = 2, selection = 3, votes = 1, favor = 900 })
check("uncast: no claim", rec.choice ~= "claim", true)
check("uncast: no claim price", rec.claim_price, nil)

-- 7. Beyond the host's vote cap: no claim.
o, s, n, rec = choose({ review = gang, option = 2, selection = 1, votes = 1, favor = 9000,
	costs = costsUpTo(12) })
check("cap: no claim", rec.choice ~= "claim", true)
check("cap: no price", rec.claim_price, nil)

-- 8. Unarmed (`DvJoinCast` alone): what it would cast is recorded, and the
-- join decides as before.
o, s, n, rec = choose({ review = braceA, option = 2, selection = 1, votes = 1, favor = 186,
	config = { DvJoinCast = true } })
check("unarmed: would claim", rec.claim, "would")
check("unarmed: the join", rec.choice, "join")
check("unarmed: A on rival 5", o == 1 and PLAYERS[s] == 5, true)

-- 9. Not on the ballot's targets (never offered ourselves): untouched.
o, s, n, rec = choose({ review = braceA, option = 2, selection = 1, votes = 1, favor = 186,
	targets = { 1, 2, 3, 4, 5 } })
check("not offered: no claim", rec.choice ~= "claim", true)

-- 10. Never on a regular resolution.
o, s, n, rec = choose({ review = braceA, option = 2, selection = 1, votes = 1, favor = 186,
	dv = false })
check("no dv: untouched", o, nil)

-- 11. The real ballot: a Science seat racing the Congress, the Diplomatic
-- Victory resolution alone; rivals carry A on player 2 with ten votes.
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
bank = 300
local before, row = run(true)
check("unarmed: not already eleven on us",
	before.option == 1 and before.selection == 0 and before.votes == 11, false)
check("unarmed: the claim it would cast", row.wc_cast_join and row.wc_cast_join.claim, "would")
config.DvJoinCast, config.DvClaimCast = true, true
local after, row2, spentAfter, modeAfter = run(true)
check("armed: A", after.option, 1)
check("armed: on us", ({ 0, 1, 2, 3, 4 })[after.selection + 1], 0)
check("armed: eleven votes (ten on player 2)", after.votes, 11)
check("armed: recorded as a claim", row2.wc_cast_join and row2.wc_cast_join.choice, "claim")
check("armed: the mode reads cast_claim", row2.requested.diplomatic_resolution_mode, "cast_claim")
check("armed: the ballot returns that mode", modeAfter, "cast_claim")
check("armed: the claim's price is spent", spentAfter, 220)
local none = run(false)
check("armed, no review: the ballot votes as before",
	none.option .. "/" .. none.selection .. "/" .. none.votes,
	before.option .. "/" .. before.selection .. "/" .. before.votes)

if failures > 0 then
	print(failures .. " failure(s)")
	os.exit(1)
end
print("dv claim cast: all ok")
