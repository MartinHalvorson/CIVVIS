-- `great_person_rival_points`: what every other living major has banked in
-- each Great Person class and earns a turn, as the shipped Great People screen
-- prints them. The seat itself is left out, a player that cannot be read is
-- skipped, a class nobody has points in is absent, and an empty answer is nil
-- rather than `{}` (which would encode as `[]`).
--
-- Run: lua5.1 tools/civ6_control/mod/rival_great_person_points_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()

local function major(totals, rates)
	return { GetGreatPeoplePoints = function()
		if totals == nil then error("not a valid instance") end
		return {
			GetPointsTotal = function(_, class) return totals[class] end,
			GetPointsPerTurn = function(_, class) return rates[class] end,
		}
	end }
end

local env = setmetatable({
	try = function(fn, fallback)
		local ok, value = pcall(fn)
		if ok then return value end
		return fallback
	end,
	CivvisLedger = {},
	Players = {
		[0] = major({ [1] = 1318, [2] = 419 }, { [1] = 45, [2] = 9 }),
		[1] = major({ [1] = 210, [2] = 0 }, { [1] = 8, [2] = 0 }),
		[3] = major(nil),
		[4] = major({ [1] = 0, [2] = 0 }, { [1] = 2.5, [2] = 0 }),
	},
	GameInfo = { GreatPersonClasses = function()
		local rows = {
			{ Index = 1, GreatPersonClassType = "GREAT_PERSON_CLASS_SCIENTIST" },
			{ Index = 2, GreatPersonClassType = "GREAT_PERSON_CLASS_ENGINEER" },
		}
		local at = 0
		return function() at = at + 1; return rows[at] end
	end },
}, { __index = _G })
local chunk = assert(loadstring(assert(source:match(
	"(CivvisLedger%.rivalGreatPersonPoints = function.-\nend;)"))))
setfenv(chunk, env)
chunk()
local export = env.CivvisLedger.rivalGreatPersonPoints

local out = export(0, { 0, 1, 3, 4 })
local scientists = out.GREAT_PERSON_CLASS_SCIENTIST
assert(#scientists == 2, "both readable rivals, not ourselves")
assert(scientists[1][1] == 210 and scientists[1][2] == 8)
assert(scientists[2][1] == 0 and scientists[2][2] == 2.5)
assert(out.GREAT_PERSON_CLASS_ENGINEER == nil, "a class nobody is in is absent")
assert(export(0, { 0, 3 }) == nil, "nobody to read is nil, never an empty table")

-- The board carries it once.
local _, count = source:gsub("\n\t\tgreat_person_rival_points = ", "")
assert(count == 1, "exported once")

print("rival_great_person_points_test: ok")
