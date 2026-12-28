-- "One more turn": the state says so once the game has its winner, and only then.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local expr = assert(source:match("\n\t\tplayed_on = (try%(function%(%).-\n\t\tend, nil%)),\n"),
	"the state must say when a decided game is played on")
local env = { try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end }
local chunk = assert(loadstring("return " .. expr)); setfenv(chunk, env)
local function says(answer)
	env.Game = { GetWinningTeam = function() return answer end }
	return chunk()
end
assert(says(nil) == nil, "a game still to be won says nothing")
assert(says(-1) == nil, "no team is no winner")
assert(says(0) == true, "the first team counts")
assert(says(3) == true, "so does any other")
env.Game = {}
assert(chunk() == nil, "a missing call must not break the state")
print("played on checks passed")
