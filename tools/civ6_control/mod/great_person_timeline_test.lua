-- Execute the shipped eligibility helper, export expressions, and recruitment
-- branch against a native timeline. No UI/game fixture is needed for these
-- isolated expressions; source extraction fails if their boundaries change.
CivvisK = CivvisK or { guard = function(fn) pcall(fn) end, attempt = function(fn) return (pcall(fn)) end }
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local function try(fn, fallback)
	local ok, value = pcall(fn)
	if ok then return value end
	return fallback
end
local timeline, eligible, requests = {}, {}, {}
local reads, checks = 0, 0
local greatPeople = {
	GetTimeline = function() reads = reads + 1; return timeline end,
	CanRecruitPerson = function(_, pid, id)
		checks = checks + 1
		assert(pid == 0)
		if eligible[id] == "throw" then error("unavailable") end
		return eligible[id]
	end,
}
local env = setmetatable({
	try = try, CivvisLedger = {},
	Game = { GetGreatPeople = function() return greatPeople end },
	GameInfo = {
		GreatPersonIndividuals = {
			[1] = { GreatPersonClassType = "SCIENTIST", GreatPersonIndividualType = "HYPATIA" },
		},
	},
	PlayerOperations = { PARAM_GREAT_PERSON_INDIVIDUAL_TYPE = "individual", RECRUIT_GREAT_PERSON = "recruit" },
	UI = { RequestPlayerOperation = function(pid, op, params)
		requests[#requests + 1] = { pid = pid, op = op, individual = params.individual }
	end },
}, { __index = _G })
-- GameInfo iterators return the row as their first result.
env.GameInfo.GreatPersonClasses = function()
	local done = false
	return function()
		if done then return nil end
		done = true; return { GreatPersonClassType = "SCIENTIST" }
	end
end
local function compile(text)
	local fn = assert(loadstring(text)); setfenv(fn, env); return fn()
end
compile(assert(source:match("(CivvisLedger%.greatPersonAvailable = function.-\nend;)")))
compile(assert(source:match("(CivvisLedger%.greatPersonTimeline = function.-\nend;)")))
compile(assert(source:match("(CivvisLedger%.greatPersonExclusions = function.-\nend;)")))
compile(assert(source:match("(CivvisLedger%.patronQuote = function.-\nend;)")))
compile(assert(source:match("(CivvisLedger%.patronAllowed = function.-\nend;)")))
local fields = { "great_person_exhausted", "great_person_costs", "great_person_offers" }
local entries = {}
for _, name in ipairs(fields) do
	local expression = assert(source:match(name .. " = (try%(function%(%).-\n\t\tend, nil%)),"))
	entries[#entries + 1] = name .. " = " .. expression
end
local opening = assert(source:match("(local greatPeopleNow = [^\n]+)"))
local snapshot = compile("return function(pid) " .. opening .. "\nreturn {" ..
	table.concat(entries, ",\n") .. "} end")
local exports = {}
for _, name in ipairs(fields) do
	exports[name] = function(pid) return snapshot(pid)[name] end
end
local branch = assert(source:match('(if kind == "gp_recruit".-return false, "gp_class_not_offered";\n\tend)'))
local recruit = compile("return function(pid, kind, verb) " .. branch .. " end")
local function check(label, got, expected)
	assert(got == expected, label .. ": got " .. tostring(got) .. ", expected " .. tostring(expected))
end
local function scenario(label, claimant, canRecruit, available)
	timeline = { { Individual = 1, Claimant = claimant, Cost = 30 } }
	eligible, requests = { [1] = canRecruit }, {}
	reads, checks = 0, 0
	local board = snapshot(0)
	local exhausted, costs, offers = board.great_person_exhausted, board.great_person_costs, board.great_person_offers
	check(label .. " one timeline", reads, 1)
	check(label .. " reservation checked once", checks, claimant ~= nil and 1 or 0)
	check(label .. " exhaustion", #exhausted == 0, available)
	check(label .. " cost", costs and costs.SCIENTIST, available and 30 or nil)
	check(label .. " offer", offers.SCIENTIST and offers.SCIENTIST.individual,
		available and "HYPATIA" or nil)
	local ok = recruit(0, "gp_recruit", "SCIENTIST")
	check(label .. " recruitment reads again", reads, 2)
	check(label .. " request", ok, canRecruit == true)
	check(label .. " request count", #requests, canRecruit == true and 1 or 0)
	if #requests > 0 then check(label .. " individual", requests[1].individual, 1) end
end
scenario("unclaimed future offer", nil, false, true)
scenario("unclaimed ready offer", nil, true, true)
scenario("reserved ready offer", 0, true, true)
scenario("already recruited", 0, false, false)
scenario("other player's claim", 1, false, false)
scenario("eligibility unavailable", 0, "throw", false)
scenario("eligibility unknown", 0, nil, false)
timeline = nil
check("unknown menu", next(snapshot(0)), nil)
timeline = {}
local empty = snapshot(0)
check("exhausted with no offers", empty.great_person_exhausted[1], "SCIENTIST")
check("no invented price", empty.great_person_costs, nil)
check("known empty menu", next(empty.great_person_offers), nil)
timeline = { { Individual = 1, Claimant = 0, Cost = 30 } }
eligible[1] = true
check("first look", snapshot(0).great_person_costs.SCIENTIST, 30)
eligible[1] = false
check("no stale reservation", snapshot(0).great_person_costs, nil)
timeline = { { Individual = 1 } }
check("unpriced person still available", #snapshot(0).great_person_exhausted, 0)
local classes = env.GameInfo.GreatPersonClasses
env.GameInfo.GreatPersonClasses = function() error("unavailable") end
timeline = { { Individual = 1, Cost = 25 }, { Individual = 1, Cost = 10 } }
local partial = snapshot(0)
check("unknown classes", partial.great_person_exhausted, nil)
check("class error does not hide the lowest price", partial.great_person_costs.SCIENTIST, 10)
check("class error does not hide offers", partial.great_person_offers.SCIENTIST.individual, "HYPATIA")
env.GameInfo.GreatPersonClasses = classes
-- Patronage quotes: absent while the host has no such call (the fixture
-- above), exported verbatim once it answers, and nil again when it throws.
timeline = { { Individual = 1, Claimant = nil, Cost = 30 } }
eligible = { [1] = true }
local bare = exports.great_person_offers(0).SCIENTIST
check("no quote without the host call", bare.patron_gold, nil)
check("no permission without the host call", bare.can_patron_faith, nil)
env.YieldTypes = { GOLD = "gold", FAITH = "faith" }
greatPeople.GetPatronizeCost = function(_, pid, id, yield)
	assert(pid == 0 and id == 1)
	if yield == "gold" then return 455 end
	if yield == "faith" then return 310 end
	error("unknown yield")
end
greatPeople.CanPatronizePerson = function(_, pid, id, yield)
	assert(pid == 0 and id == 1)
	return yield == "faith"
end
local quoted = exports.great_person_offers(0).SCIENTIST
check("gold quote", quoted.patron_gold, 455)
check("faith quote", quoted.patron_faith, 310)
check("gold refused", quoted.can_patron_gold, false)
check("faith allowed", quoted.can_patron_faith, true)
check("the offer itself is unchanged", quoted.individual, "HYPATIA")
greatPeople.GetPatronizeCost = function() error("host threw") end
local thrown = exports.great_person_offers(0).SCIENTIST
check("a throwing host leaves no quote", thrown.patron_gold, nil)
check("permission still read", thrown.can_patron_faith, true)

-- A timeline can contain an unclaimed person whose class a trait forbids
-- for this player. Other players still see that person on the same timeline.
local function rows(list)
	return function()
		local i = 0
		return function() i = i + 1; return list[i] end
	end
end
local function config(civ, leader)
	return {
		GetCivilizationTypeName = function() return civ end,
		GetLeaderTypeName = function() return leader end,
	}
end
env.PlayerConfigurations = {
	[0] = config("MAORI", "KUPE"),
	[1] = config("KONGO", "MVEMBA"),
	[2] = config("KONGO", "NZINGA"),
}
local info = env.GameInfo
info.GreatPersonIndividuals[2] = { GreatPersonClassType = "WRITER", GreatPersonIndividualType = "WRITING" }
info.GreatPersonIndividuals[3] = { GreatPersonClassType = "PROPHET", GreatPersonIndividualType = "FOUNDING" }
info.CivilizationTraits = rows({ { CivilizationType = "MAORI", TraitType = "MANA" } })
info.LeaderTraits = rows({ { LeaderType = "MVEMBA", TraitType = "RELIGIOUS_CONVERT" } })
info.ExcludedGreatPersonClasses = rows({
	{ TraitType = "MANA", GreatPersonClassType = "WRITER" },
	{ TraitType = "RELIGIOUS_CONVERT", GreatPersonClassType = "PROPHET" },
})
info.GreatPersonClasses = rows({ { GreatPersonClassType = "WRITER" }, { GreatPersonClassType = "PROPHET" } })
greatPeople.CanPatronizePerson = nil
greatPeople.GetPatronizeCost = nil
timeline = { { Individual = 2, Cost = 30 }, { Individual = 3, Cost = 60 } }
local maori = exports.great_person_offers(0)
check("Maori trait excludes the Writer", maori.WRITER, nil)
check("Maori can see the Prophet", maori.PROPHET.individual, "FOUNDING")
check("class still has a cost", exports.great_person_costs(0).WRITER, 30)
check("trait exclusion does not exhaust a class", #exports.great_person_exhausted(0), 0)
local mvemba = exports.great_person_offers(1)
check("leader trait excludes the Prophet", mvemba.PROPHET, nil)
check("Writer still available to another seat", mvemba.WRITER.individual, "WRITING")
check("same civ, different leader", exports.great_person_offers(2).PROPHET.individual, "FOUNDING")
timeline = { { Individual = 2, Cost = 30 } }
check("only offer excluded is an empty screen", next(exports.great_person_offers(0)), nil)
check("unknown player leaves the timeline alone", exports.great_person_offers(4).WRITER.individual, "WRITING")
info.LeaderTraits = nil
check("civilization rule alone", next(exports.great_person_offers(0)), nil)
info.ExcludedGreatPersonClasses = function() error("rule data unavailable") end
check("no proof of exclusion", exports.great_person_offers(0).WRITER.individual, "WRITING")
print("all Great Person timeline checks passed")
