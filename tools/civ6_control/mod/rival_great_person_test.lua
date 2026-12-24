-- `rivals[].units[].great_person`: a rival's visible General or Admiral carries
-- the person it is, which says whose units it helps. Any other unit, a person
-- the database does not name and a read that throws carry nothing, and the
-- unit's row stands.
--
-- The helper and the field are read from the shipped source and evaluated on
-- their own: the full board export walks the whole host API.
--
-- Run: lua5.1 tools/civ6_control/mod/rival_great_person_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()

local body = assert(source:match("\nCivvisK%.seenGreatPerson = (function%(unit%).-\nend);"),
	"the helper is defined")
assert(not body:find("_G", 1, true), "no _G in mod Lua")

-- The field is in a rival's unit row, once, and nowhere else.
local first = assert(source:find("theirUnits[#theirUnits + 1] = {", 1, true), "the rivals' units")
local at = assert(source:find("great_person = CivvisK.seenGreatPerson(unit),", 1, true), "exported")
assert(at > first and at - first < 3000, "the field is in the row of a rival's unit")
assert(not source:find("CivvisK.seenGreatPerson(unit)", at + 60, true), "exported once")

local threw = 0
local chunk = assert(loadstring("return " .. body))
setfenv(chunk, {
	try = function(fn, fallback)
		local ok, value = pcall(fn)
		if ok then return value end
		threw = threw + 1
		return fallback
	end,
	GameInfo = { GreatPersonIndividuals = {
		[7] = { GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_SUN_TZU" },
	} },
})
local seen = chunk()

local function unit(person, individual)
	return { GetGreatPerson = function()
		return { IsGreatPerson = function() return person end,
			GetIndividual = function() return individual end }
	end }
end

assert(seen(unit(true, 7)).individual == "GREAT_PERSON_INDIVIDUAL_SUN_TZU")
assert(seen(unit(false, 7)) == nil, "a Warrior is nobody")
assert(seen(unit(true, 9)) == nil, "a person the database does not name")
assert(seen({ GetGreatPerson = function() return nil end }) == nil)
assert(threw == 0)
assert(seen({ GetGreatPerson = function() error("Not a valid instance") end }) == nil)
assert(threw == 1, "a read that throws is reported")

print("rival_great_person_test: ok")
