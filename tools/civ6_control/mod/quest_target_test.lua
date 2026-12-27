-- What a city-state asks for is told only inside a sentence in the player's language.
-- `CivvisK.requestTarget` names the unit, district, technology, civic or Great Person in
-- it, also where the language inflects the name.
--
-- Civ VI keeps the forms of a name in one text, `Archer|of an archer|...`, and a sentence
-- picks one by its number: `{1_UnitName[8]}`. Polish does so in all five sentences, German
-- and Russian for Great People. Only the first form was looked for.
--
-- Run: lua5.1 tools/civ6_control/mod/quest_target_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local block = assert(source:match("CivvisK%.requestsRead = {};\n.-\nend\n"), "the function is present")
assert(source:find("target = CivvisK.requestTarget(questInfo, description),", 1, true),
	"the state export asks it")

-- A small Locale: `{2_Name[3]}` is the third form of the second argument, or its first.
local TEXT, lookups = {}, 0
local function form(value, number)
	local forms = {}
	for one in string.gmatch((TEXT[value] or value) .. "|", "(.-)|") do forms[#forms + 1] = one end
	return forms[number] or forms[1]
end
local Locale = { Lookup = function(tag, ...)
	lookups = lookups + 1
	local given = { ... }
	local text = string.gsub(TEXT[tag] or tag, "{(%d)_%a+(%[?%d*%]?)}", function(which, number)
		return form(given[tonumber(which)], tonumber(string.match(number, "%d+")) or 1)
	end)
	return form(text, 1)
end }

local rows = {
	-- The longer name stands before the shorter one it holds: the last match is not the longest.
	Units = { { UnitType = "UNIT_WARRIOR_MONK", Name = "LOC_WARRIOR_MONK" }, { UnitType = "UNIT_WARRIOR", Name = "LOC_WARRIOR" },
		{ UnitType = "UNIT_ARCHER", Name = "LOC_ARCHER" } },
	Districts = { { DistrictType = "DISTRICT_CAMPUS", Name = "LOC_CAMPUS" }, { DistrictType = "DISTRICT_HARBOR", Name = "LOC_HARBOR" } },
	Technologies = { { TechnologyType = "TECH_MINING", Name = "LOC_MINING" }, { TechnologyType = "TECH_WRITING", Name = "LOC_WRITING" } },
	Civics = { { CivicType = "CIVIC_EARLY_EMPIRE", Name = "LOC_EARLY_EMPIRE" } },
	GreatPersonClasses = { { GreatPersonClassType = "GREAT_PERSON_CLASS_WRITER", Name = "LOC_WRITER", IconString = "[ICON_GreatWriter]" },
		{ GreatPersonClassType = "GREAT_PERSON_CLASS_ARTIST", Name = "LOC_ARTIST", IconString = "[ICON_GreatArtist]" } },
}
local GameInfo = {}
for name, list in pairs(rows) do
	GameInfo[name] = function() local i = 0; return function() i = i + 1; return list[i] end end
end
local quests = {}
for _, kind in ipairs({ "TRAIN_UNIT_TYPE", "ZONE_DISTRICT_TYPE", "TRIGGER_TECH_BOOST", "TRIGGER_CIVIC_BOOST",
		"RECRUIT_GREAT_PERSON_CLASS", "SEND_TRADE_ROUTE" }) do
	quests[kind] = { QuestType = "QUEST_" .. kind, InstanceDescription = "SAY_" .. kind }
end

-- The agent's helper, and the function on its own.
local function language(texts)
	TEXT = texts
	local env = setmetatable({ CivvisK = {}, Locale = Locale, GameInfo = GameInfo, try = function(fn, otherwise)
		local ok, value = pcall(fn)
		if ok then return value end
		return otherwise
	end }, { __index = _G })
	local chunk = assert(loadstring(block)); setfenv(chunk, env); chunk()
	return function(kind, sentence) return env.CivvisK.requestTarget(quests[kind], sentence) end
end
-- The sentence the game shows for a request.
local function said(kind, name, icon)
	if icon then return Locale.Lookup("SAY_" .. kind, icon, name) end
	return Locale.Lookup("SAY_" .. kind, name)
end
local function check(got, wanted, what)
	if got ~= wanted then error(what .. ": " .. tostring(got) .. " instead of " .. tostring(wanted), 2) end
end

local english = {
	LOC_WARRIOR = "Warrior", LOC_WARRIOR_MONK = "Warrior Monk", LOC_ARCHER = "Archer", LOC_CAMPUS = "Campus", LOC_HARBOR = "Harbor",
	LOC_MINING = "Mining", LOC_WRITING = "Writing", LOC_EARLY_EMPIRE = "Early Empire", LOC_WRITER = "Great Writer", LOC_ARTIST = "Great Artist",
	SAY_TRAIN_UNIT_TYPE = "We want one {1_UnitName} from you.", SAY_ZONE_DISTRICT_TYPE = "Build a {1_DistrictName} for us.",
	SAY_TRIGGER_TECH_BOOST = "Find out about {1_TechnologyName}.", SAY_TRIGGER_CIVIC_BOOST = "Think about {1_CivicName}.",
	SAY_RECRUIT_GREAT_PERSON_CLASS = "Invite one {1_IconString} {2_ClassName}.", SAY_SEND_TRADE_ROUTE = "Send us a Trader.",
}
-- The same sentences with the second or third form of the name, none of which holds the first.
local inflected = {
	LOC_WARRIOR = "wojownik|wojowniku|wojakom", LOC_WARRIOR_MONK = "mnich|mnichu|mnisim wojakom", LOC_ARCHER = "strzelec|strzelcu|strzelcom",
	LOC_CAMPUS = "Kampus|x|kampusowi", LOC_HARBOR = "Port|x|portowi", LOC_MINING = "Kopalnia|x|kopalni", LOC_WRITING = "Pismo|x|pisma",
	LOC_EARLY_EMPIRE = "Imperium|x|imperia", LOC_WRITER = "Pisarz|pisarza", LOC_ARTIST = "Artysta|artysty",
	SAY_TRAIN_UNIT_TYPE = "Dajcie {1_UnitName[3]}.", SAY_ZONE_DISTRICT_TYPE = "Budujcie {1_DistrictName[3]}.",
	SAY_TRIGGER_TECH_BOOST = "Poznajcie {1_TechnologyName[3]}.", SAY_TRIGGER_CIVIC_BOOST = "Rozwijajcie {1_CivicName[3]}.",
	SAY_RECRUIT_GREAT_PERSON_CLASS = "Znajdźcie {1_IconString} {2_ClassName[2]}.", SAY_SEND_TRADE_ROUTE = "Handlujcie.",
}
for name, texts in pairs({ english = english, inflected = inflected }) do
	local target = language(texts)
	for _, case in ipairs({
		{ "TRAIN_UNIT_TYPE", "LOC_WARRIOR", "UNIT_WARRIOR" }, { "TRAIN_UNIT_TYPE", "LOC_WARRIOR_MONK", "UNIT_WARRIOR_MONK" },
		{ "TRAIN_UNIT_TYPE", "LOC_ARCHER", "UNIT_ARCHER" }, { "ZONE_DISTRICT_TYPE", "LOC_HARBOR", "DISTRICT_HARBOR" },
		{ "TRIGGER_TECH_BOOST", "LOC_WRITING", "TECH_WRITING" }, { "TRIGGER_CIVIC_BOOST", "LOC_EARLY_EMPIRE", "CIVIC_EARLY_EMPIRE" },
		{ "RECRUIT_GREAT_PERSON_CLASS", "LOC_ARTIST", "GREAT_PERSON_CLASS_ARTIST", "[ICON_GreatArtist]" },
		-- The icon is not what tells two requests apart.
		{ "RECRUIT_GREAT_PERSON_CLASS", "LOC_WRITER", "GREAT_PERSON_CLASS_WRITER", "[ICON_GreatPerson]" },
	}) do
		local sentence = said(case[1], case[2], case[4])
		if name == "inflected" then assert(not sentence:find(form(case[2], 1), 1, true), sentence) end
		check(target(case[1], sentence), case[3], name .. " " .. sentence)
	end
	-- Nothing to name, and nothing asked of the texts.
	lookups = 0
	check(target("SEND_TRADE_ROUTE", texts.SAY_SEND_TRADE_ROUTE), nil, "a Trader")
	check(target("TRAIN_UNIT_TYPE", ""), nil, "no sentence")
	assert(lookups == 0, "looked up " .. lookups)
end

-- A sentence put together in another way: the longest bare name in it counts.
local target = language(english)
check(target("TRAIN_UNIT_TYPE", "A Warrior Monk, please."), "UNIT_WARRIOR_MONK", "the longest name")
check(target("TRAIN_UNIT_TYPE", "A Warrior, please."), "UNIT_WARRIOR", "the bare name")
-- Each sentence is read once, one that names nothing we know too.
for _, sentence in ipairs({ "A Warrior, please.", "A Lancer, please." }) do
	local first = target("TRAIN_UNIT_TYPE", sentence)
	lookups = 0
	check(target("TRAIN_UNIT_TYPE", sentence), first, sentence)
	assert(lookups == 0, sentence .. " was read again")
end
check(target("TRAIN_UNIT_TYPE", "A Lancer, please."), nil, "a unit nobody knows")
-- The same words from another kind of request are another question.
check(target("TRIGGER_TECH_BOOST", "A Warrior, please."), nil, "no technology")

print("quest target checks passed")
