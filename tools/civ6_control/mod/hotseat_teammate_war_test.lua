-- Offline regression for the hotseat rule that a CIVVIS seat never declares
-- war on another CIVVIS seat (`CivvisHotseatTeammate`).
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_teammate_war_test.lua
--
-- Hotseat rhai5-match-20261217T051110Z: on turn 137 both other CIVVIS seats
-- opened `faith-war-at-match-point-2` against HolyRoller, whose Buddhism was
-- the majority religion of 5 of the 6 majors, and declared war on turn 138.
-- A hotseat result is ours when any of our seats wins, so a war between two
-- of them only costs the shared result.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local exported = { CivvisHotseatTeammate = true, CivvisApplyOrder = true, CivvisK = true }
setmetatable(_G, { __index = function(_, key)
	if exported[key] then return rawget(_G, key); end
	return stub()
end })

CivvisControlConfig = { PeaceRetryTurns = 5, DealSessions = false }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local teammate = rawget(_G, "CivvisHotseatTeammate")
assert(type(teammate) == "function", "CivvisControlAgent.lua did not export CivvisHotseatTeammate")
local applyOrder = rawget(_G, "CivvisApplyOrder")
assert(type(applyOrder) == "function", "CivvisControlAgent.lua did not export CivvisApplyOrder")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end

local cfg = CivvisControlConfig

-- The rule itself.
check("outside hotseat nobody is a teammate", teammate(0, 1), false)
cfg.Hotseat = true
cfg.HotseatSeats = { 0, 1, 2 }
check("independent by default: no undeclared teammates", teammate(1, 0), false)
cfg.HotseatSeatsNeverWar = true
check("two CIVVIS seats are teammates when team mode is enabled", teammate(1, 0), true)
check("seat numbers may come as text", teammate("2", "0"), true)
check("an AI rival is no teammate", teammate(1, 3), false)
check("a seat is not its own teammate", teammate(0, 0), false)
check("an unknown target is no teammate", teammate(0, nil), false)
check("a seat outside the list has no teammates", teammate(4, 0), false)
cfg.HotseatSeatsNeverWar = false
check("switched off: no teammates", teammate(1, 0), false)
cfg.HotseatSeatsNeverWar = true
cfg.HotseatSeats = nil
check("no seat list: no teammates", teammate(1, 0), false)
cfg.HotseatSeatsNeverWar = nil

-- The order arm: a CIVVIS `war` order on a fellow seat is refused before
-- anything else is asked of the engine; one on an AI rival goes on.
local asked = {}
local function seat(pid)
	return {
		GetDiplomacy = function()
			return {
				IsAtWarWith = function(_, other)
					asked[#asked + 1] = other
					return false
				end,
				CanDeclareWarOn = function() return true end,
			}
		end,
	}
end
Players = setmetatable({}, { __index = function() return { IsMajor = function() return true end } end })
local function war(pid, subject, turn)
	asked = {}
	return applyOrder(seat(pid), pid, { kind = "war", subject = tostring(subject), verb = "DECLARE" }, turn)
end

cfg.Hotseat = true
cfg.HotseatSeats = { 0, 1, 2 }
local ok, reason = war(1, 0, 136)
check("default independent seats are not refused as teammates", reason ~= "hotseat_teammate", true)
cfg.HotseatSeatsNeverWar = true
ok, reason = war(1, 0, 137)
check("a seat's declaration on a fellow seat is refused", ok, false)
check("as a teammate", reason, "hotseat_teammate")
check("before the engine is asked anything", #asked, 0)
ok, reason = war(2, 0, 137)
check("so is the other seat's", reason, "hotseat_teammate")

ok, reason = war(1, 3, 137)
check("a declaration on an AI rival is not a teammate's", reason ~= "hotseat_teammate", true)
check("and reaches the engine", #asked > 0, true)

cfg.HotseatSeatsNeverWar = false
ok, reason = war(1, 0, 139)
check("switched off: a fellow seat is no longer refused as one", reason ~= "hotseat_teammate", true)
cfg.HotseatSeatsNeverWar = nil

cfg.Hotseat = nil
ok, reason = war(1, 0, 141)
check("outside hotseat the rule is silent", reason ~= "hotseat_teammate", true)

if failures > 0 then error(string.format("%d hotseat teammate check(s) failed", failures)) end
print("hotseat teammate war: all checks passed")
