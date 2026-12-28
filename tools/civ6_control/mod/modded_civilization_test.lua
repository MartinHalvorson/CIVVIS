-- A civilization from another mod: the planner reads its own units, districts and
-- buildings by the name of what they replace, and its orders are turned back.
-- Loads the shipped agent. Run: lua5.1 tools/civ6_control/mod/modded_civilization_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local checks, failures = 0, 0
local function check(name, got, want)
	checks = checks + 1
	if got == want then print("ok " .. name) else
		failures = failures + 1
		print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
	end
end
local function stub()
	return setmetatable({}, { __index = function() return stub() end, __call = function() return stub() end,
		__newindex = function() end })
end

-- What two civilizations of other mods call their own. Put together here, because
-- a whole name in quotes has to be one that Civ VI ships (tests.yml, control-mod).
local function foreign(kind, name) return kind .. "_" .. name end
local GUARD, DIGGER = foreign("UNIT", "FOO_GUARD"), foreign("UNIT", "DIGGER_FOO")
local CAMPUS, THEIRS = foreign("DISTRICT", "FOO"), foreign("DISTRICT", "BAR")
local SHELVES, ANYBODYS, GONE =
	foreign("BUILDING", "FOO"), foreign("BUILDING", "ANYBODYS"), foreign("BUILDING", "GONE")

-- The database: what two mods and the game itself bring.
local TABLES = {
	CivilizationTraits = {
		{ CivilizationType = "CIVILIZATION_FOO", TraitType = "TRAIT_FOO_CAMPUS" },
		{ CivilizationType = "CIVILIZATION_FOO", TraitType = "TRAIT_FOO_LIBRARY" },
		{ CivilizationType = "CIVILIZATION_BAR", TraitType = "TRAIT_BAR_CAMPUS" },
		{ CivilizationType = "CIVILIZATION_RUSSIA", TraitType = "TRAIT_LAVRA" },
		{ CivilizationType = "CIVILIZATION_EGYPT", TraitType = "TRAIT_CIVILIZATION_UNIT_EGYPTIAN_CHARIOT_ARCHER" },
	},
	LeaderTraits = {
		{ LeaderType = "LEADER_FOO", TraitType = "TRAIT_LEADER_FOO" },
		{ LeaderType = "LEADER_PETER_GREAT", TraitType = "TRAIT_LEADER_PETER" },
		{ LeaderType = "LEADER_CLEOPATRA", TraitType = "TRAIT_LEADER_CLEOPATRA" },
	},
	UnitReplaces = {
		{ CivUniqueUnitType = GUARD, ReplacesUnitType = "UNIT_SWORDSMAN" },
		{ CivUniqueUnitType = DIGGER, ReplacesUnitType = "UNIT_BUILDER" },
		-- Under Standard Rules and Rise and Fall; Gathering Storm deletes this row.
		{ CivUniqueUnitType = "UNIT_EGYPTIAN_CHARIOT_ARCHER", ReplacesUnitType = "UNIT_HEAVY_CHARIOT" },
	},
	DistrictReplaces = {
		{ CivUniqueDistrictType = CAMPUS, ReplacesDistrictType = "DISTRICT_CAMPUS" },
		{ CivUniqueDistrictType = THEIRS, ReplacesDistrictType = "DISTRICT_CAMPUS" },
		{ CivUniqueDistrictType = "DISTRICT_LAVRA", ReplacesDistrictType = "DISTRICT_HOLY_SITE" },
	},
	BuildingReplaces = {
		{ CivUniqueBuildingType = SHELVES, ReplacesBuildingType = "BUILDING_LIBRARY" },
		-- As a Secret Society's: it replaces one, and belongs to no civilization.
		{ CivUniqueBuildingType = ANYBODYS, ReplacesBuildingType = "BUILDING_MONUMENT" },
		{ CivUniqueBuildingType = GONE, ReplacesBuildingType = "BUILDING_SHRINE" },
	},
}
local ROWS = {
	Units = { [GUARD] = { TraitType = "TRAIT_LEADER_FOO" }, [DIGGER] = { TraitType = "TRAIT_LEADER_FOO" },
		UNIT_EGYPTIAN_CHARIOT_ARCHER = { TraitType = "TRAIT_CIVILIZATION_UNIT_EGYPTIAN_CHARIOT_ARCHER" } },
	Districts = { [CAMPUS] = { TraitType = "TRAIT_FOO_CAMPUS" }, [THEIRS] = { TraitType = "TRAIT_BAR_CAMPUS" },
		DISTRICT_LAVRA = { TraitType = "TRAIT_LAVRA" } },
	Buildings = { [SHELVES] = { TraitType = "TRAIT_FOO_LIBRARY" }, [ANYBODYS] = {} },
}
GameInfo = setmetatable({}, { __index = function(_, name)
	return setmetatable({}, {
		__index = function(_, key) if ROWS[name] then return ROWS[name][key] end return nil end,
		__call = function()
			local at, rows = 0, TABLES[name] or {}
			return function() at = at + 1; return rows[at] end
		end,
	})
end })
local seat = { civ = "CIVILIZATION_FOO", leader = "LEADER_FOO" }
PlayerConfigurations = setmetatable({}, { __index = function()
	return setmetatable({ GetCivilizationTypeName = function() return seat.civ end,
		GetLeaderTypeName = function() return seat.leader end }, { __index = function() return stub() end })
end })
Game = setmetatable({ GetLocalPlayer = function() return 3 end }, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function() return stub() end })
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
UI = { GetElapsedTime = function() return 1 end }
CivvisControlConfig = { OrdersDb = "/tmp/fake.sqlite", RunTag = "test-run", Survey = false }
local channel = {}
DB = { Query = function(sql)
	if sql:find("civvis.orders", 1, true) then return channel end
	return { { n = 1 } }
end }
local OWN = { CivvisK = true, CivvisSurvey = true, CivvisFetchOrders = true, CivvisSolo = true }
setmetatable(_G, { __index = function(_, name) if OWN[name] then return nil end return stub() end })
local say = print
print = function() end
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
print = say
local K = CivvisK

-- The agent's own writer, as `emit` sends an event to the planner.
local file = assert(io.open(here .. "/CivvisControlAgent.lua")); local source = file:read("*a"); file:close()
local writer = assert(source:match("\n(local wireQuote;\n.-)\nCivvisK%.FIRAXIS_KINDS"))
local cfg = { SoloEmbedded = true }
local sent = {}
CivvisSolo = { channel = { emit = function(kind, _, text) sent[#sent + 1] = { kind = kind, text = text } end } }
local emit = assert(loadstring("local cfg = ...; " .. writer .. "\nreturn emit"))(cfg)
local function told(kind, payload)
	emit(kind, payload)
	return (sent[#sent].text:gsub(',"ctx":.*', "}"))
end

-- Which kinds the rules know is Rust's to say: its own test holds this same list to them
-- (`the_agent_keeps_the_names_of_the_uniques_the_rules_know`).
local rust = assert(io.open(here .. "/../../../src/mirror/host_fact_tests.rs"))
local list = assert(rust:read("*a"):match('\nconst FIRAXIS_KINDS: &str = "(.-)";'))
rust:close()
local function sorted(text)
	local names = {}
	for name in text:gmatch("[%w_]+") do names[#names + 1] = name end
	table.sort(names)
	return table.concat(names, " ")
end
check("the names it keeps are those the rules know", sorted(K.FIRAXIS_KINDS), sorted(list))

-- A civilization of the game: the planner's rules know what is its own.
seat.civ, seat.leader = "CIVILIZATION_RUSSIA", "LEADER_PETER_GREAT"
CivvisSurvey()
check("Russia keeps its Lavra", K.ownKinds, nil)
check("on the board", told("state", { a = "DISTRICT_LAVRA" }), '{"a":"DISTRICT_LAVRA"}')
channel = { { seq = 0, kind = "produce", subject = 7, verb = "DISTRICT_LAVRA" } }
check("and in its orders", CivvisFetchOrders(12, 0)[1].verb, "DISTRICT_LAVRA")

-- Egypt's archers replace the Heavy Chariot without Gathering Storm. The planner knows
-- them by name, as soldiers who shoot. A Heavy Chariot does not.
seat.civ, seat.leader = "CIVILIZATION_EGYPT", "LEADER_CLEOPATRA"
CivvisSurvey()
check("Egypt keeps its Chariot Archers", told("state", { a = "UNIT_EGYPTIAN_CHARIOT_ARCHER" }),
	'{"a":"UNIT_EGYPTIAN_CHARIOT_ARCHER"}')
channel = { { seq = 0, kind = "produce", subject = 7, verb = "UNIT_EGYPTIAN_CHARIOT_ARCHER" } }
check("and orders them", CivvisFetchOrders(12, 0)[1].verb, "UNIT_EGYPTIAN_CHARIOT_ARCHER")

-- A civilization of a mod, also where the survey itself is switched off.
seat.civ, seat.leader = "CIVILIZATION_FOO", "LEADER_FOO"
CivvisSurvey()
check("the own district is told as a Campus", told("state", { a = CAMPUS }), '{"a":"DISTRICT_CAMPUS"}')
check("the own building as a Library", told("state", { a = SHELVES }), '{"a":"BUILDING_LIBRARY"}')
check("the leader's unit as a Swordsman", told("tiles", { a = { GUARD } }), '{"a":["UNIT_SWORDSMAN"]}')
check("a name that begins like one of Firaxis' too", told("state", { a = DIGGER }), '{"a":"UNIT_BUILDER"}')
check("also as the name of a field", told("state", { a = { [CAMPUS] = 2 } }), '{"a":{"DISTRICT_CAMPUS":2}}')
check("and in a receipt", told("order_verified", { a = CAMPUS }), '{"a":"DISTRICT_CAMPUS"}')
check("another civilization's is not ours", told("state", { a = THEIRS }), '{"a":"' .. THEIRS .. '"}')
check("nor what belongs to none", told("state", { a = ANYBODYS }), '{"a":"' .. ANYBODYS .. '"}')
check("other names stay", told("state", { a = "DISTRICT_HARBOR", b = 3 }), '{"a":"DISTRICT_HARBOR","b":3}')

channel = {
	{ seq = 0, kind = "produce", subject = 7, verb = "DISTRICT_CAMPUS" },
	{ seq = 1, kind = "purchase", subject = 7, verb = "UNIT_SWORDSMAN" },
	{ seq = 2, kind = "produce", subject = 8, verb = "UNIT_SETTLER" },
	{ seq = 3, kind = "unit", subject = 9, x = 4, y = 5 },
}
local rows = CivvisFetchOrders(12, 0)
check("a Campus is ordered as its own", rows[1].verb, CAMPUS)
check("a Swordsman too", rows[2].verb, GUARD)
check("another order stays", rows[3].verb, "UNIT_SETTLER")
check("so does one without a name", rows[4].verb, nil)
check("asked again, the same", CivvisFetchOrders(12, 0)[1].verb, CAMPUS)

-- The planner inside the mod answers through its own channel, or not at all.
check("no answer stays none", K.ownOrders(nil), nil)
check("both channels are read this way", select(2, source:gsub("return CivvisK%.ownOrders%(", "")), 2)

-- A mod's leader for a civilization of the game.
seat.civ = "CIVILIZATION_RUSSIA"
CivvisSurvey()
check("its leader's unit is told", told("state", { a = GUARD }), '{"a":"UNIT_SWORDSMAN"}')
check("its Lavra stays", told("state", { a = "DISTRICT_LAVRA" }), '{"a":"DISTRICT_LAVRA"}')
check("the other civilization's district is a stranger's now", told("state", { a = CAMPUS }), '{"a":"' .. CAMPUS .. '"}')

print(checks .. " checks, " .. failures .. " failures")
os.exit(failures == 0 and 0 or 1)
