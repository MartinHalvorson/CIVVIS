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

-- Run: lua5.1 tools/civ6_control/mod/wc_carry_tie_test.lua
-- Opt-in (`WcCarryTie`): a regular resolution whose winning option is ours and
-- whose target ties ours for the most votes buys the one more vote that
-- carries our own target outright (`CivvisWcJoinCast`, `carry`), when the
-- host's table has it and the bank pays it. Loads the actual agent.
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
local GP = { "LOC_GREAT_PERSON_CLASS_SCIENTIST_NAME", "LOC_GREAT_PERSON_CLASS_ARTIST_NAME",
	"LOC_GREAT_PERSON_CLASS_GENERAL_NAME" }
local function choose(q)
	q.rtype = q.rtype or "WC_RES_PATRONAGE"
	q.pid = 0
	q.targets = q.targets or GP
	q.config = q.config or { WcCarryTie = true }
	q.costs = q.costs == nil and COSTS or q.costs
	q.favor = q.favor or 33
	q.kindOf = function(r) return r.Kind end
	return CivvisWcJoinCast(q)
end

-- 1. Patronage: A on the Great Scientist, our free vote making it 8 against
-- the Artist's 8 (civvis-t11-20261204T232423Z t74 in shape). Armed: a second
-- vote on the Scientist, for costs[1].
local patronage = review("WC_RES_PATRONAGE", { UNCAST, sel(1, 1, GP[1], 4), sel(2, 1, GP[2], 5),
	sel(3, 1, GP[1], 3), sel(4, 1, GP[2], 3), sel(5, 2, GP[3], 1) })
local o, s, n, rec = choose({ review = patronage, option = 1, selection = 1, votes = 1 })
check("carry: A", o, 1)
check("carry: on our own target", GP[s], GP[1])
check("carry: two votes", n, 2)
check("carry: recorded", rec.choice, "carry")
check("carry: its price is the second vote", rec.carry_price, 4)
check("carry: no stand reason left", rec.why, nil)
check("carry: before was the free vote", rec.before_votes, 1)

-- 2. Unarmed: the vote stands, and what it would do is recorded.
o, s, n, rec = choose({ review = patronage, option = 1, selection = 1, votes = 1,
	config = { WcJoinCast = true } })
check("unarmed: stands", o, nil)
check("unarmed: a tie", rec.why, "tie")
check("unarmed: would carry", rec.carry, "would")
check("unarmed: priced", rec.carry_price, 4)

-- 3. A bank short of the price stands.
o, s, n, rec = choose({ review = patronage, option = 1, selection = 1, votes = 1, favor = 3 })
check("short bank: stands", o, nil)
check("short bank: why", rec.why, "tie_unaffordable")

-- 4. A host table that stops short of the vote stands.
o, s, n, rec = choose({ review = patronage, option = 1, selection = 1, votes = 1,
	costs = { [0] = 0, MaxVotes = 1 } })
check("no price in the table: stands", o, nil)
check("no price in the table: why", rec.why, "tie_unaffordable")

-- 5. No table passed: a plain tie.
o, s, n, rec = choose({ review = patronage, option = 1, selection = 1, votes = 1, costs = false })
check("no table: stands", o, nil)
check("no table: a tie", rec.why, "tie")
check("no table: no carry read", rec.carry, nil)

-- 6. Three bought votes in the tie: the fourth costs costs[3] - costs[2].
local bought = review("WC_RES_PATRONAGE", { UNCAST, sel(1, 1, GP[1], 4), sel(2, 1, GP[2], 7) })
o, s, n, rec = choose({ review = bought, option = 1, selection = 1, votes = 3, favor = 40 })
check("bought: four votes", n, 4)
check("bought: the fourth's price", rec.carry_price, 12)

-- 7. A tie our target is not in settles: the vote joins the first tied target
-- the ballot offers (the Artist, before the General), no purchase.
local others = review("WC_RES_PATRONAGE", { UNCAST, sel(1, 1, GP[2], 5), sel(2, 1, GP[3], 5) })
o, s, n, rec = choose({ review = others, option = 1, selection = 1, votes = 1 })
check("not ours: settles on A", o, 1)
check("not ours: on the first tied target offered", GP[s], GP[2])
check("not ours: the free vote", n, 1)
check("not ours: recorded", rec.choice, "settle")
check("not ours: no carry", rec.carry_price, nil)
o, s, n, rec = choose({ review = others, option = 1, selection = 1, votes = 1,
	config = { WcJoinCast = true } })
check("not ours, unarmed: stands", o, nil)
check("not ours, unarmed: would settle", rec.settle, "would")
check("not ours, unarmed: on the Artist", rec.settle_target, GP[2])

-- 7b. Global Energy Treaty in shape (civvis-t11-20261204T230639Z t113): our
-- B vote with three bought votes loses; A ties two power plants. The vote
-- joins A on the first of them offered with the free vote.
local PLANTS = { "LOC_BUILDING_POWER_PLANT_EXPANSION2_NAME", "LOC_BUILDING_COAL_POWER_PLANT_NAME",
	"LOC_BUILDING_FOSSIL_FUEL_POWER_PLANT_NAME" }
local energy = review("WC_RES_GLOBAL_ENERGY_TREATY", { UNCAST, sel(1, 1, PLANTS[3], 3),
	sel(2, 1, PLANTS[2], 2), sel(3, 1, PLANTS[2], 1), sel(4, 1, PLANTS[3], 0), sel(5, 2, PLANTS[1], 1) })
o, s, n, rec = choose({ rtype = "WC_RES_GLOBAL_ENERGY_TREATY", review = energy, targets = PLANTS,
	option = 2, selection = 1, votes = 3 })
check("energy: A", o, 1)
check("energy: the coal plant, offered before the fossil one", PLANTS[s], PLANTS[2])
check("energy: one vote, two bought ones back", n, 1)

-- 7c. A tie we are one of stands: the choice between us and a rival is the
-- ballot's.
local relations = review("WC_RES_PUBLIC_RELATIONS", { UNCAST, sel(1, 1, "3", 2), sel(2, 1, "0", 2),
	sel(3, 2, "4", 1) })
o, s, n, rec = choose({ rtype = "WC_RES_PUBLIC_RELATIONS", review = relations, targets = { 0, 1, 2, 3, 4 },
	option = 2, selection = 5, votes = 1 })
check("us tied: stands", o, nil)
check("us tied: a tie", rec.why, "tie")
check("us tied: no settle", rec.settle_target, nil)

-- 8. An option tie stands (the host gave option ties to our option 68 of 75).
local optionTie = review("WC_RES_PATRONAGE", { UNCAST, sel(1, 2, GP[2], 3), sel(2, 1, GP[1], 2) })
o, s, n, rec = choose({ review = optionTie, option = 1, selection = 1, votes = 1 })
check("option tie: stands", o, nil)
check("option tie: no carry", rec.carry_price, nil)

-- 9. Never on the Diplomatic Victory resolution.
local dvTie = review("WC_RES_DIPLOVICTORY", { UNCAST, sel(1, 1, "1", 4), sel(2, 1, "0", 3) })
o, s, n, rec = choose({ rtype = "WC_RES_DIPLOVICTORY", review = dvTie, targets = { 0, 1, 2 },
	option = 1, selection = 1, votes = 1, dv = true, config = { WcCarryTie = true, DvJoinCast = true } })
check("Diplomatic Victory: stands", o, nil)
check("Diplomatic Victory: no carry", rec.carry_price, nil)

-- 10. The real ballot (the harness of wc_join_cast_test.lua, a seat that does
-- not race the Congress, so the free vote is the ballot's): a Trade Treaty on
-- which the rivals tie player 3 with our own claim.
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
			{ Type = "WC_RES_TRADE_TREATY", TargetType = "PlayerType", PossibleTargets = { 0, 1, 2, 3, 4 } } }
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
		sel(0, -1, "", 0), sel(1, 1, "3", 4), sel(2, 1, "0", 3), sel(3, 2, "4", 1), sel(4, 1, "3", 0) } } } }
	local _, spent = vote(0)
	return requests[1], contexts[1], spent
end
local before, row, spentBefore = run()
check("unarmed: A on us with the free vote", before.option .. "/" .. before.selection .. "/" .. before.votes, "1/0/1")
check("unarmed: a tie", row.wc_cast_join and row.wc_cast_join.why, "tie")
check("unarmed: would carry", row.wc_cast_join and row.wc_cast_join.carry, "would")
config.WcCarryTie = true
local after, row2, spentAfter = run()
check("armed: A on us", after.option .. "/" .. after.selection, "1/0")
check("armed: two votes", after.votes, 2)
check("armed: recorded", row2.wc_cast_join and row2.wc_cast_join.choice, "carry")
check("armed: the second vote's Favor is spent", spentAfter - spentBefore, 4)
check("armed: the request carries the votes", row2.requested.votes, 2)

if failures > 0 then
	print(failures .. " failure(s)")
	os.exit(1)
end
print("wc carry tie: all ok")
