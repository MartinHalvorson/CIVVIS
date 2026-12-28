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
-- ... and with 19 Favor left (59 in all) it cannot: the redirect stands, on the
-- four votes that carry it (six on rival 4 against rival 1's five).
o, s, n, rec = choose({ review = redirect, option = 1, selection = 5, votes = 5, favor = 19 })
check("redirect, short: unaffordable", rec.claim_why, "claim_unaffordable")
check("redirect, short: the ballot's vote already matches", rec.why, "already")
check("redirect, short: still on rival 4", o == 1 and PLAYERS[s] == 4, true)
check("redirect, short: one vote back", n .. "/" .. tostring(rec.choice), "4/trim")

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

-- 5b. ... unless the claim outruns it: a whole session sooner, and the rival
-- not at twenty by then. civvis-t12-20261228T022501Z t131: 10 points, 663
-- Favor, five rivals on B, rival 2 on 12. Seventeen votes carry A, 544 Favor.
local gangOnTwo = review({ UNCAST, sel(1, 2, "2", 2), sel(2, 2, "0", 1), sel(3, 2, "2", 4),
	sel(4, 2, "2", 3), sel(5, 2, "2", 6) })
local function outrun(points, held, more)
	local q = { review = gangOnTwo, option = 2, selection = 3, votes = 1, favor = 663,
		points = points, rivalPoints = { [1] = 6, [2] = held, [3] = 7, [4] = 5, [5] = 6 } }
	for k, v in pairs(more or {}) do q[k] = v end
	return choose(q)
end
o, s, n, rec = outrun(10, 12)
check("outruns: A on us with seventeen", o .. "/" .. PLAYERS[s or 1] .. "/" .. n, "1/0/17")
check("outruns: a claim", rec.choice, "claim")
check("outruns: recorded", rec.outruns, true)
check("outruns: its price", rec.claim_price, 544)
-- One Favor short, a rival that would be there too, no session spared, and
-- points nobody read: the denial stands.
check("outruns, short", ({ outrun(10, 12, { favor = 543 }) })[4].claim_why, "claim_unaffordable")
check("rival on 14: stands", ({ outrun(10, 14) })[4].claim_why, "denial_passing")
check("no session spared: stands", ({ outrun(9, 4) })[4].claim_why, "denial_passing")
check("our points unread: stands", ({ outrun(nil, 12) })[4].claim_why, "denial_passing")
check("theirs unread: stands", ({ outrun(10, nil) })[4].claim_why, "denial_passing")
-- civvis-t12-20261228T020543Z t131: rival 1 on 16 with fifteen votes on
-- itself, ours nine on B. The claim (sixteen votes) would lift it to 19.
local close = review({ UNCAST, sel(1, 1, "1", 15), sel(2, 1, "2", 3), sel(3, 2, "1", 5),
	sel(4, 2, "1", 1), sel(5, 2, "1", 4) })
o, s, n, rec = choose({ review = close, option = 2, selection = 2, votes = 9, favor = 432,
	points = 10, rivalPoints = { [1] = 16, [2] = 2, [3] = 4, [4] = 3, [5] = 3 } })
check("rival on 16: the denial stands", rec.claim_why, "denial_passing")
-- civvis-t11-20261220T133526Z t135: 6 points, 80 Favor, rival 4 on 9.
local early = review({ UNCAST, sel(1, 1, "1", 5), sel(2, 2, "4", 4), sel(3, 2, "4", 5) })
o, s, n, rec = choose({ review = early, option = 2, selection = 5, votes = 1, favor = 80,
	points = 6, rivalPoints = { [1] = 5, [2] = 3, [3] = 2, [4] = 9, [5] = 1 } })
check("rival on 9: the claim, six votes", rec.choice .. "/" .. n, "claim/6")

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

-- 10b. The denial. The claim is out of reach, A carries a rival, and the
-- cast votes price a B on it: the same matching point, and the rival's +2
-- becomes a -2.
local function points(...)
	local out = {}
	for id, p in ipairs({ ... }) do out[id] = p end
	return out
end
-- civvis-t12-20261222T105623Z t152: rival 1 (15 points) carries A 14 to 11;
-- our nine-vote claim (144) loses to its ten. 172 Favor in all.
local fifteen = review({ UNCAST, sel(1, 1, "1", 10), sel(2, 2, "1", 4), sel(3, 1, "3", 4),
	sel(4, 2, "1", 2), sel(5, 2, "1", 5) })
local function atFifteen(more)
	local q = { review = fifteen, option = 1, selection = 1, votes = 9, favor = 28,
		rivalPoints = points(15, 3, 3, 1, 1) }
	for k, v in pairs(more or {}) do q[k] = v end
	return choose(q)
end
o, s, n, rec = atFifteen()
check("deny: B", o, 2)
check("deny: on rival 1", PLAYERS[s or 1], 1)
check("deny: four votes, 15 against 14", n, 4)
check("deny: recorded", rec.choice, "deny")
check("deny: its price", rec.deny_price, 24)
check("deny: the claim was out of reach", rec.claim_why, "claim_unaffordable")
check("deny: what it was", rec.before_option .. "/" .. rec.before_target .. "/" .. rec.before_votes, "1/0/9")
-- One Favor short of the price: the join, as before.
o, s, n, rec = atFifteen({ votes = 1, favor = 23 })
check("deny, short: unaffordable", rec.deny_why, "deny_unaffordable")
check("deny, short: joins", rec.choice, "join")
check("deny, exactly paid", ({ atFifteen({ votes = 1, favor = 24 }) })[3], 4)
-- A rival nobody has to fear yet is joined for the point.
o, s, n, rec = atFifteen({ rivalPoints = points(7, 3, 3, 1, 1) })
check("deny, seven points: joins", rec.choice, "join")
check("deny, seven points: not priced", rec.deny_price, nil)
check("deny, eight points", ({ atFifteen({ rivalPoints = points(8, 3, 3, 1, 1) }) })[1], 2)
-- Unknown points are not a contender's.
check("deny, no points read: joins", ({ atFifteen({ rivalPoints = false }) })[4].choice, "join")
-- The claim still comes first when the bank pays it.
o, s, n, rec = atFifteen({ favor = 76 })
check("deny: the claim first", rec.choice .. "/" .. o .. "/" .. n, "claim/1/11")
-- Unarmed, or with a rival still to vote: as before.
check("deny, unarmed: joins", ({ atFifteen({ config = { DvJoinCast = true } }) })[4].choice, "join")
o, s, n, rec = atFifteen({ review = review({ UNCAST, sel(1, 1, "1", 10), sel(2, 2, "1", 4),
	sel(3, 1, "3", 4), sel(4, 2, "1", 2), sel(5, -1, "", 0) }) })
check("deny, a rival uncast: joins", rec.choice, "join")

-- civvis-t12-20261220T214446Z t131: rival 4 (9 points) by 6 to 4, our free B
-- vote one of five. Three votes carry B, 12 Favor.
local nine = review({ UNCAST, sel(1, 2, "4", 1), sel(2, 2, "4", 1), sel(3, 2, "4", 1),
	sel(4, 1, "4", 6), sel(5, 2, "4", 1) })
o, s, n, rec = choose({ review = nine, option = 2, selection = 5, votes = 1, favor = 78,
	rivalPoints = points(5, 3, 1, 9, 1) })
check("nine points: B on rival 4 with three", o .. "/" .. PLAYERS[s] .. "/" .. n, "2/4/3")
-- civvis-t12-20261221T010720Z t131: our free B vote ties 9 to 9, and the
-- host breaks a tie either way. One more vote (4 Favor) settles it.
o, s, n, rec = choose({ review = review({ UNCAST, sel(1, 2, "5", 4), sel(2, 2, "5", 3),
	sel(3, 2, "5", 1), sel(4, 1, "4", 2), sel(5, 1, "5", 7) }), option = 2, selection = 6,
	votes = 1, favor = 82, rivalPoints = points(3, 4, 4, 2, 10) })
check("tie: B on rival 5 with two", o .. "/" .. PLAYERS[s] .. "/" .. n, "2/5/2")
-- civvis-t11-20261210T091422Z t151: rivals 3 (10 points) and 4 (4) tie on A;
-- the denial is on the one nearer twenty. 40 Favor is the most it spends
-- below twelve points. (We are not on this ballot's list: on it, the claim
-- costs the same 40 and comes first.)
local two = review({ UNCAST, sel(2, 2, "3", 5), sel(3, 1, "3", 4), sel(4, 1, "4", 4),
	sel(5, 1, "5", 1) })
o, s, n, rec = choose({ review = two, option = 2, selection = 2, votes = 3, favor = 149,
	rivalPoints = points(0, 6, 10, 4, 6), targets = { 2, 3, 4, 5 } })
check("two tied: B on rival 3 with five", o .. "/" .. ({ 2, 3, 4, 5 })[s] .. "/" .. n, "2/3/5")
check("two tied: 40 Favor", rec.deny_price, 40)
-- Rival 1 by 16 to 10: seven votes, 84 Favor. Over the limit at eleven
-- points, paid at twelve.
local dear = review({ UNCAST, sel(1, 1, "1", 16), sel(2, 2, "1", 5), sel(3, 2, "1", 5) })
local function atDear(held)
	return choose({ review = dear, option = 2, selection = 2, votes = 1, favor = 100,
		rivalPoints = points(held, 3, 3) })
end
o, s, n, rec = atDear(11)
check("dear: over the limit at eleven", rec.deny_why, "deny_unaffordable")
check("dear: joins at eleven", rec.choice, "join")
check("dear: seven votes at twelve", ({ atDear(12) })[3], 7)
-- B already carries, on us or on a rival: nothing to deny.
o, s, n, rec = choose({ review = gang, option = 2, selection = 1, votes = 1, favor = 0,
	rivalPoints = points(3, 3, 3, 3, 12) })
check("B on us: no denial", rec.deny_target, nil)
o, s, n, rec = choose({ review = denial, option = 2, selection = 4, votes = 1, favor = 900,
	rivalPoints = points(3, 3, 12, 3, 3) })
check("B on a rival: stands", rec.why, "already")
-- A tie our own claim is in may still pay us: it stands.
o, s, n, rec = choose({ review = review({ UNCAST, sel(1, 1, "1", 6), sel(2, 2, "1", 5) }),
	option = 1, selection = 1, votes = 6, favor = 10, rivalPoints = points(12, 3) })
check("our own tie: stands", o, nil)
check("our own tie: why", rec.why, "tie")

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
-- Short of the claim, the real ballot denies: player 4 holds 8 points and
-- carries A by 6 to 5; the claim costs 84, the denial 4.
bank = 50
requests, contexts = {}, {}
liveReview = { Resolutions = { { Type = DV, PlayerSelections = { sel(0, -1, "", 0),
	sel(1, 2, "4", 1), sel(3, 2, "4", 4), sel(2, 2, "4", 0), sel(4, 1, "4", 6) } } } }
liveReview.Resolutions[1].PlayerSelections[4] = nil
local _, spentDeny, _, _, _, _, modeDeny = vote(0)
check("armed, short: B on player 4 with two",
	requests[1].option .. "/" .. requests[1].selection .. "/" .. requests[1].votes, "2/4/2")
check("armed, short: the mode reads cast_deny", modeDeny, "cast_deny")
check("armed, short: the denial's price is spent", spentDeny, 4)
bank = 300
local none = run(false)
check("armed, no review: the ballot votes as before",
	none.option .. "/" .. none.selection .. "/" .. none.votes,
	before.option .. "/" .. before.selection .. "/" .. before.votes)

if failures > 0 then
	print(failures .. " failure(s)")
	os.exit(1)
end
print("dv claim cast: all ok")
