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

-- Run: lua5.1 tools/civ6_control/mod/wc_join_cast_test.lua
-- Every regular resolution, opt-in (`WcJoinCast`): the review already carries
-- the rivals' cast votes at our ballot, so our vote moves onto the option and
-- target they carry with it -- the same outcome, the fewest of our votes, and
-- the point a matching vote earns (`CivvisWcJoinCast`). Loads the actual agent.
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

-- A review row: `Kind` stands in for GameInfo.Resolutions[Type].ResolutionType.
local function review(kind, selections, extra)
	local rows = { { Kind = kind, PlayerSelections = selections } }
	for _, row in ipairs(extra or {}) do rows[#rows + 1] = row end
	return { Resolutions = rows }
end
local function sel(who, option, target, votes)
	return { PlayerID = who, OptionChosen = option, ResolutionTarget = target, Votes = votes }
end
local UNCAST = sel(0, -1, "", 0)
local function choose(q)
	q.pid = q.pid or 0
	q.config = q.config or { WcJoinCast = true }
	q.kindOf = function(r) return r.Kind end
	return CivvisWcJoinCast(q)
end

-- 1. Luxury, six players (civvis-t11-20261204T234201Z t173 in shape): the
-- rivals ban Cotton with 26 votes; we bought six votes for A on Citrus.
local LUX = { "LOC_RESOURCE_CITRUS_NAME", "LOC_RESOURCE_COTTON_NAME",
	"LOC_RESOURCE_TURTLES_NAME", "LOC_RESOURCE_COCOA_NAME" }
local banCotton = review("WC_RES_LUXURY", { UNCAST,
	sel(1, 2, "LOC_RESOURCE_TURTLES_NAME", 7), sel(2, 1, "LOC_RESOURCE_COCOA_NAME", 2),
	sel(3, 2, "LOC_RESOURCE_COTTON_NAME", 8), sel(4, 2, "LOC_RESOURCE_COTTON_NAME", 12),
	sel(5, 2, "LOC_RESOURCE_COTTON_NAME", 6) })
local o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", review = banCotton, targets = LUX,
	option = 1, selection = 1, votes = 6 })
check("a losing A on our luxury joins the ban", o, 2)
check("on the luxury the rivals ban", LUX[s], "LOC_RESOURCE_COTTON_NAME")
check("with the free vote: five bought votes come back", n, 1)
check("recorded as a join", rec.choice, "join")
check("what it replaced", rec.before_option .. "/" .. rec.before_target .. "/" .. rec.before_votes,
	"1/LOC_RESOURCE_CITRUS_NAME/6")
check("the rivals' option tallies", rec.rival_a .. "/" .. rec.rival_b, "2/33")
check("the outcome it keeps", rec.keep_option .. "/" .. rec.keep_target, "2/LOC_RESOURCE_COTTON_NAME")

-- 2. Already on the outcome: nothing moves.
o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", review = banCotton, targets = LUX,
	option = 2, selection = 2, votes = 1 })
check("a vote already matching stands", o, nil)
check("and says so", rec.why, "already")

-- 3. A tie between two banned luxuries (civvis-t11-20261205T010743Z t92):
-- the host breaks it, and our vote cannot say which way: it stands.
local LUX2 = { "LOC_RESOURCE_COCOA_NAME", "LOC_RESOURCE_TOBACCO_NAME", "LOC_RESOURCE_MARBLE_NAME" }
local tie = review("WC_RES_LUXURY", { UNCAST,
	sel(1, 2, "LOC_RESOURCE_MARBLE_NAME", 6), sel(2, 2, "LOC_RESOURCE_TOBACCO_NAME", 7),
	sel(3, 2, "LOC_RESOURCE_MARBLE_NAME", 7), sel(4, 2, "LOC_RESOURCE_TOBACCO_NAME", 6),
	sel(5, 1, "LOC_RESOURCE_COCOA_NAME", 1) })
o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", review = tie, targets = LUX2,
	option = 1, selection = 1, votes = 1 })
check("a tied target stands", o, nil)
check("and says why", rec.why, "tie")
-- An option tie our votes make (civvis-t11-20261204T134549Z t132: five rival
-- A votes against our five B; the host gave it to B, and an 11-11 elsewhere
-- to A): it stands, though one move would have scored.
o, s, n, rec = choose({ rtype = "WC_RES_PUBLIC_WORKS", targets = { "S", "T" }, option = 2,
	selection = 1, votes = 5, review = review("WC_RES_PUBLIC_WORKS", { UNCAST,
		sel(1, 1, "T", 1), sel(2, 1, "T", 1), sel(3, 1, "S", 1), sel(4, 1, "S", 1), sel(5, 1, "S", 1) }) })
check("an option tie stands", o, nil)
check("and says why", rec.why, "tie")

-- 4. Our votes carry the option but not the target (the target is the one
-- the winning option's own voters put first): the vote moves onto that
-- target, keeping as many votes as the option needs.
local works = review("WC_RES_PUBLIC_WORKS", { UNCAST,
	sel(1, 1, "Y", 10), sel(2, 2, "Z", 12) })
o, s, n, rec = choose({ rtype = "WC_RES_PUBLIC_WORKS", review = works, targets = { "X", "Y", "Z" },
	option = 1, selection = 1, votes = 4 })
check("the option our votes carry stays", o, 1)
check("on the target option A's voters put first", ({ "X", "Y", "Z" })[s], "Y")
check("three of four votes still carry option A", n, 3)

-- 5. Player targets: the review names players as strings, the ballot as numbers.
local players = { 0, 1, 2, 3 }
local trade = review("WC_RES_TRADE_TREATY", { UNCAST,
	sel(1, 1, "3", 4), sel(2, 1, "3", 3), sel(3, 1, "3", 5) })
o, s, n, rec = choose({ rtype = "WC_RES_TRADE_TREATY", review = trade, targets = players,
	option = 1, selection = 1, votes = 1 })
check("A on the rivals' trading partner", o, 1)
check("player 3", players[s], 3)

-- 6. What stands.
o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", targets = LUX, option = 1, selection = 1, votes = 1,
	review = review("WC_RES_LUXURY", { sel(0, 1, "LOC_RESOURCE_CITRUS_NAME", 1),
		sel(1, 2, "LOC_RESOURCE_COTTON_NAME", 9) }) })
check("a review that carries our vote is last session's: stands", o, nil)
check("and says why", rec.why, "review_has_ours")
o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", targets = LUX, option = 1, selection = 1, votes = 1,
	review = review("WC_RES_PATRONAGE", { UNCAST, sel(1, 1, "LOC_GREAT_PERSON_CLASS_WRITER_NAME", 3) }) })
check("no review row of this kind: stands", o, nil)
check("and says why", rec.why, "no_review")
o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", targets = LUX, option = 1, selection = 1, votes = 1,
	review = review("WC_RES_LUXURY", { UNCAST }) })
check("no rival vote yet: stands", o, nil)
check("and says why", rec.why, "no_rival_votes")
o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", targets = { "LOC_RESOURCE_CITRUS_NAME" },
	option = 1, selection = 1, votes = 1, review = banCotton })
check("a winner the ballot does not offer: stands", o, nil)
check("and says why", rec.why, "not_offered")
o, s, n, rec = choose({ rtype = "WC_RES_DIPLOVICTORY", targets = players, option = 2, selection = 2,
	votes = 1, review = review("WC_RES_DIPLOVICTORY", { UNCAST, sel(1, 1, "1", 9) }) })
check("the Diplomatic Victory resolution is never touched", o == nil and rec == nil, true)
local split = review("WC_RES_PUBLIC_WORKS", { UNCAST, sel(1, 1, "X", 14), sel(2, 2, "Y", 15) })
o, s, n, rec = choose({ rtype = "WC_RES_PUBLIC_WORKS", review = split, targets = { "X", "Y" },
	option = 1, selection = 1, votes = 1 })
check("a tie our vote made: stands", o, nil)
check("and says why", rec.why, "tie")

-- 7. Unarmed: the reading only.
o, s, n, rec = choose({ rtype = "WC_RES_LUXURY", review = banCotton, targets = LUX,
	option = 1, selection = 1, votes = 6, config = {} })
check("unarmed: the ballot stands", o, nil)
check("unarmed: what it would cast", rec.would, "join")
check("unarmed: recorded unarmed", rec.armed, false)
check("unarmed: no choice", rec.choice, nil)

-- 8. Replay: the arm against every rival ballot of a resolution, the outcome
-- with and without it. A join never changes the winner, and always matches it.
local function winner(selections, ours)
	local all = {}
	for _, x in ipairs(selections) do
		if x.PlayerID ~= 0 and x.OptionChosen > 0 then
			all[#all + 1] = { x.OptionChosen, tostring(x.ResolutionTarget), x.Votes }
		end
	end
	all[#all + 1] = ours
	local byOption = { 0, 0 }
	for _, v in ipairs(all) do byOption[v[1]] = byOption[v[1]] + v[3] end
	local won = byOption[1] > byOption[2] and 1 or (byOption[2] > byOption[1] and 2 or 0)
	local byTarget = {}
	for _, v in ipairs(all) do
		if v[1] == won then byTarget[v[2]] = (byTarget[v[2]] or 0) + v[3] end
	end
	local top, best, tied = -1, nil, false
	for k, v in pairs(byTarget) do
		if v > top then top, best, tied = v, k, false elseif v == top then tied = true end
	end
	return won .. "|" .. (tied and "tie" or tostring(best))
end
local cases = { { banCotton, LUX, 1, 1, 6 }, { works, { "X", "Y", "Z" }, 1, 1, 4 },
	{ trade, players, 1, 1, 1 } }
local kept, matched = 0, 0
for i, c in ipairs(cases) do
	local before = { c[3], tostring(c[2][c[4]]), c[5] }
	o, s, n = choose({ rtype = c[1].Resolutions[1].Kind, review = c[1], targets = c[2],
		option = c[3], selection = c[4], votes = c[5] })
	local after = { o, tostring(c[2][s]), n }
	local was, now = winner(c[1].Resolutions[1].PlayerSelections, before),
		winner(c[1].Resolutions[1].PlayerSelections, after)
	if was == now then kept = kept + 1 end
	if now == after[1] .. "|" .. after[2] then matched = matched + 1 end
end
check("every join keeps the winner", kept, #cases)
check("and every join matches it", matched, #cases)

-- 9. The real ballot (the harness of dv_join_winner_test.lua): a Science seat
-- racing the Congress, one Trade Treaty on which three rivals already put A
-- on player 3.
local function upvalue(fn, key)
	for i = 1, 100 do
		local name, value = debug.getupvalue(fn, i)
		if name == nil then break end
		if name == key then return value end
	end
	error("missing upvalue " .. key)
end
local tick = upvalue(CivvisQueue.onUiPulse, "tick")
local config = { Play = true, CivvisDecides = false, CounterResolutions = false,
	VictoryLane = "science", ScienceCongressRacer = true }
debug.setupvalue(tick, (function()
	for i = 1, 100 do if debug.getupvalue(tick, i) == "cfg" then return i end end
end)(), config)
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
local function run(withReview)
	requests, contexts = {}, {}
	liveReview = withReview and { Resolutions = { { Type = "WC_RES_TRADE_TREATY", PlayerSelections = {
		sel(0, -1, "", 0), sel(1, 1, "3", 4), sel(2, 1, "3", 3), sel(3, 1, "3", 5), sel(4, 1, "4", 2) } } } } or nil
	local _, spent = vote(0)
	return requests[1], contexts[1], spent
end
local before, row, spentBefore = run(true)
check("unarmed: the ballot votes as before (A on us)", before.option .. "/" .. before.selection, "1/0")
check("unarmed: the reading is recorded", row.wc_cast_join and row.wc_cast_join.would, "join")
check("unarmed: no choice", row.wc_cast_join and row.wc_cast_join.choice, nil)
config.WcJoinCast = true
local after, row2, spentAfter = run(true)
check("armed: A", after.option, 1)
check("armed: on player 3, whom the rivals carry", after.selection, 3)
check("armed: the free vote", after.votes, 1)
check("armed: recorded as a join", row2.wc_cast_join and row2.wc_cast_join.choice, "join")
check("armed: spends no more than before", spentAfter <= spentBefore, true)
check("armed: what the ballot asked for is the join", row2.requested.selection, 3)
local none = run(false)
check("armed, no review: the ballot votes as before", none.option .. "/" .. none.selection, "1/0")

if failures > 0 then
	print(failures .. " failure(s)")
	os.exit(1)
end
print("wc join cast: all ok")
