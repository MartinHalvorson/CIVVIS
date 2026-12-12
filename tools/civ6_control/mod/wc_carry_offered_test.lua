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

-- Run: lua5.1 tools/civ6_control/mod/wc_carry_offered_test.lua
-- Opt-in (`WcCarryOffered`): a regular resolution our vote would miss, on a
-- target the ballot does not offer, a tie we are one of or an option tie,
-- buys the fewest votes that carry an offered option and target
-- (`CivvisWcJoinCast`, `offer`). Loads the actual agent.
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


local function review(kind, selections)
	return { Resolutions = { { Kind = kind, PlayerSelections = selections } } }
end
local function sel(who, option, target, votes)
	return { PlayerID = who, OptionChosen = option, ResolutionTarget = target, Votes = votes }
end
local UNCAST = sel(0, -1, "", 0)
local COSTS = { [0] = 0, [1] = 4, [2] = 12, [3] = 24, [4] = 40 }
local GP = { "LOC_GREAT_PERSON_CLASS_GENERAL_NAME", "LOC_GREAT_PERSON_CLASS_SCIENTIST_NAME" }
local ARMED = { WcJoinCast = true, WcCarryTie = true, WcCarryOffered = true }
local UNARMED = { WcJoinCast = true, WcCarryTie = true }
local function choose(q)
	q.rtype = q.rtype or "WC_RES_PUBLIC_RELATIONS"
	q.pid = 0
	q.config = q.config or ARMED
	q.costs = q.costs == nil and COSTS or q.costs
	q.favor = q.favor or 33
	q.kindOf = function(r) return r.Kind end
	if q.playerTargets == nil then q.playerTargets = true end
	return CivvisWcJoinCast(q)
end
COSTS.MaxVotes = 5

-- 1. The rivals carry a major we have not met (civvis-t11-20261211T050856Z
-- t72): A 2 on player 1, not offered, 1 on 4 and 1 on 5, B 1 on 3. Two votes
-- put 4 on top, for 4 Favor.
local unmet = review("WC_RES_PUBLIC_RELATIONS", { UNCAST, sel(1, 1, "1", 1), sel(2, 1, "1", 1),
	sel(3, 2, "3", 1), sel(4, 1, "4", 1), sel(5, 1, "5", 1) })
local o, s, n, rec = choose({ review = unmet, targets = { "0", "4", "5" }, option = 2, selection = 1, votes = 1 })
check("unmet: A", o, 1)
check("unmet: on the first rival offered that it carries", s, 2)
check("unmet: three votes to two", n, 2)
check("unmet: recorded", rec.choice, "offer")
check("unmet: price", rec.offer_price, 4)
check("unmet: no stand reason left", rec.why, nil)
check("unmet: what the ballot had", rec.before_option .. "/" .. rec.before_target .. "/" .. rec.before_votes, "2/0/1")

-- 2. Unarmed: the vote stands, and what it would do is recorded.
o, s, n, rec = choose({ review = unmet, targets = { "0", "4", "5" }, option = 2, selection = 1, votes = 1,
	config = UNARMED })
check("unarmed: stands", o, nil)
check("unarmed: why", rec.why, "not_offered")
check("unarmed: would", rec.offer, "would")
check("unarmed: priced", rec.offer_target .. "/" .. rec.offer_votes .. "/" .. rec.offer_price, "4/2/4")

-- 3. The bank and the cap. A bank of 3 cannot pay the second vote.
o, s, n, rec = choose({ review = unmet, targets = { "0", "4", "5" }, option = 2, selection = 1, votes = 1, favor = 3 })
check("short bank: stands", o, nil)
check("short bank: no offer", rec.offer_target, nil)
local block = review("WC_RES_TRADE_TREATY", { UNCAST, sel(1, 1, "1", 5), sel(2, 1, "2", 1) })
local TT = { rtype = "WC_RES_TRADE_TREATY", review = block, targets = { "0", "2" }, option = 1, selection = 1,
	votes = 1, favor = 200, costs = { [0] = 0, [1] = 4, [2] = 12, [3] = 24, [4] = 40, [5] = 60, MaxVotes = 6 } }
local function trade(extra)
	local q = {}
	for k, v in pairs(TT) do q[k] = v end
	for k, v in pairs(extra) do q[k] = v end
	return choose(q)
end
o, s, n, rec = trade({})
check("cap: five votes on 2 (40 Favor) before six on us", (o or "-") .. "/" .. (s or "-") .. "/" .. (n or "-"), "1/2/5")
o = trade({ config = { WcCarryOffered = true, WcCarryOfferedMaxFavor = 24 } })
check("cap: 24 Favor does not buy it", o, nil)
o, s, n = trade({ config = { WcCarryOffered = true, WcCarryOfferedMaxFavor = 24 }, points = 17 })
check("last points: the bank does", n, 5)
o = trade({ config = { WcCarryOffered = true, WcCarryOfferedMaxFavor = 24 }, points = 16 })
check("last points: not a point earlier", o, nil)

-- 4. A tie we are one of (civvis-t11-20261211T053931Z t92): A one each on us,
-- 5, 4, 1 and 3. Public Relations' A doubles the Grievances around its
-- target, so the free vote goes to a rival, not to us.
local tied = review("WC_RES_PUBLIC_RELATIONS", { UNCAST, sel(1, 1, "0", 1), sel(2, 1, "5", 1),
	sel(3, 1, "4", 1), sel(4, 1, "1", 1), sel(5, 1, "3", 1) })
o, s, n, rec = choose({ review = tied, targets = { "0", "1", "4" }, option = 2, selection = 1, votes = 1 })
check("tied: the free vote on a rival", (o or "-") .. "/" .. (s or "-") .. "/" .. (n or "-"), "1/2/1")
check("tied: free", rec.offer_price, 0)
-- Nobody else offered is tied: us, for the point.
o, s, n = choose({ review = tied, targets = { "0" }, option = 2, selection = 1, votes = 1 })
check("tied: us when only we are offered", (o or "-") .. "/" .. (s or "-") .. "/" .. (n or "-"), "1/1/1")

-- 5. A resolution whose A helps its target goes to us at the same price.
local migration = review("WC_RES_MIGRATION_TREATY", { UNCAST, sel(1, 1, "1", 2), sel(2, 1, "0", 6),
	sel(3, 1, "2", 6), sel(4, 1, "4", 8), sel(5, 1, "5", 7) })
o, s, n, rec = choose({ rtype = "WC_RES_MIGRATION_TREATY", review = migration, targets = { "1", "2", "0" },
	option = 1, selection = 1, votes = 1 })
check("ours: us before a rival at one price", (o or "-") .. "/" .. (s or "-") .. "/" .. (n or "-"), "1/3/3")

-- 6. An option tie (civvis-t11-20261211T053931Z t52): the rivals split 12 to
-- 13 on one Great Person class and our lone A on another made it 13 all.
local split = review("WC_RES_PATRONAGE", { UNCAST, sel(1, 1, GP[2], 12), sel(2, 2, GP[2], 13) })
o, s, n, rec = choose({ rtype = "WC_RES_PATRONAGE", review = split, targets = GP, option = 1, selection = 1,
	votes = 1, playerTargets = false })
check("option tie: joins the side one ahead, free", (o or "-") .. "/" .. (s or "-") .. "/" .. (n or "-"), "2/2/1")

-- 7. A result a rival at match point voted for pays it too: not that one.
o, s, n, rec = choose({ review = unmet, targets = { "0", "4", "5" }, option = 2, selection = 1, votes = 1,
	rivalPoints = { [4] = 18, [5] = 12 } })
check("match point: the next rival instead", (o or "-") .. "/" .. (s or "-") .. "/" .. (n or "-"), "1/3/2")

-- 8. The rules before it keep their cases: a target the ballot offers is
-- still joined with the free vote, and a vote that wins still stands.
local offered = review("WC_RES_PUBLIC_RELATIONS", { UNCAST, sel(1, 1, "4", 2), sel(2, 1, "4", 1), sel(3, 2, "3", 1) })
o, s, n, rec = choose({ review = offered, targets = { "0", "4" }, option = 2, selection = 1, votes = 1 })
check("offered: a join", rec.choice, "join")
o, s, n, rec = choose({ review = offered, targets = { "0", "4" }, option = 1, selection = 2, votes = 1 })
check("already ours: stands", o, nil)
check("already ours: no offer", rec.offer_target, nil)

-- 9. Never on the Diplomatic Victory resolution, nor without the cost table.
local dv = review("WC_RES_DIPLOVICTORY", { UNCAST, sel(1, 1, "1", 2), sel(2, 1, "2", 1) })
o, s, n, rec = choose({ rtype = "WC_RES_DIPLOVICTORY", review = dv, targets = { "0", "2" }, option = 2,
	selection = 2, votes = 1, dv = true, config = { WcCarryOffered = true, DvJoinCast = true } })
check("Diplomatic Victory: stands", o, nil)
check("Diplomatic Victory: no offer", rec.offer_target, nil)
o, s, n, rec = choose({ review = unmet, targets = { "0", "4", "5" }, option = 2, selection = 1, votes = 1, costs = false })
check("no table: stands", o, nil)

-- 10. The real ballot (the harness of wc_carry_tie_test.lua): the rivals carry
-- a Trade Treaty for player 3, whom the ballot does not offer.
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
	VictoryLane = "science", ScienceCongressRacer = false }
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
			{ Type = "WC_RES_TRADE_TREATY", TargetType = "PlayerType", PossibleTargets = { 0, 1, 2, 4 } } }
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
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4 } end }
GameInfo = { Resolutions = { WC_RES_TRADE_TREATY = { ResolutionType = "WC_RES_TRADE_TREATY", Hash = 7 } } }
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
	liveReview = { Resolutions = { { Type = "WC_RES_TRADE_TREATY", PlayerSelections = {
		sel(0, -1, "", 0), sel(1, 1, "3", 2), sel(2, 1, "0", 1), sel(3, 1, "3", 1), sel(4, 1, "4", 1) } } } }
	local _, spent = vote(0)
	return requests[1], contexts[1], spent
end
local before, row, spentBefore = run()
check("ballot unarmed: A on us with the free vote", before.option .. "/" .. before.selection .. "/" .. before.votes, "1/0/1")
check("ballot unarmed: not offered", row.wc_cast_join and row.wc_cast_join.why, "not_offered")
check("ballot unarmed: would", row.wc_cast_join and row.wc_cast_join.offer, "would")
config.WcCarryOffered = true
local after, row2, spentAfter = run()
check("ballot armed: us, with three votes", after.option .. "/" .. after.selection .. "/" .. after.votes, "1/0/3")
check("ballot armed: recorded", row2.wc_cast_join and row2.wc_cast_join.choice, "offer")
check("ballot armed: its Favor is spent", spentAfter - spentBefore, 12)

if failures > 0 then
	print(failures .. " failure(s)")
	os.exit(1)
end
print("wc carry offered: all ok")
