-- The seat says which known rival AI mods (`RivalModIds`) the game has active.
--
-- civ6_play.py refuses a game whose answer is not the opponent the run asked
-- for (`rival_mods_drift`), so the answer must be exact both ways: a requested
-- mod that is not active is missing from the list, a stock-AI game answers an
-- empty list (`[]` on the wire), and a Modding call that throws is "not
-- active", never an error that takes the whole seat event down.
--
-- Run: lua5.1 tools/civ6_control/mod/rival_mods_seat_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local expr = assert(source:match("rival_mods = (%(function%(%).-end%)%(%)),"),
	"the seat event must carry rival_mods")
local RS = "99D9DDFE-85FB-2D92-1893-92A015B5899A"
local OTHER = "00000000-0000-0000-0000-000000000001"
local active = {}
local env = setmetatable({
	try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end,
	cfg = { RivalModIds = { OTHER, RS } },
	Modding = { IsModActive = function(id) return active[id] == true end },
}, {__index = _G})
local chunk = assert(loadstring("return " .. expr)); setfenv(chunk, env)

local function ids(list) return table.concat(list, ",") end

assert(ids(chunk()) == "", "a stock-AI game reports no rival mod")
active[RS] = true
assert(ids(chunk()) == RS, "an active known mod is reported by its id")
active[OTHER] = true
assert(ids(chunk()) == OTHER .. "," .. RS, "every active known mod is reported, requested or not")

env.Modding = { IsModActive = function() error("no modding here") end }
assert(ids(chunk()) == "", "a Modding call that throws reads as not active")
env.Modding = { IsModActive = function() return 1 end }
assert(ids(chunk()) == "", "only a real true counts as active")
env.cfg = {}
assert(ids(chunk()) == "", "a config without RivalModIds reports nothing active")

print("rival mods seat checks passed")
