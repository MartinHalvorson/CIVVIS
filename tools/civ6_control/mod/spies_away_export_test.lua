-- Execute the shipped state entries for the Spies the unit list leaves out: those on
-- their way to another city, and those a rival has caught.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local entries = assert(source:match("(\n\t\tspies_travelling = .-)\n\t\t%-%- Our own two culture%-victory counters"))
local US, MALI, ROME = 0, 2, 5
local function person(id, caught, travelling)
 local diplomacy = {
  GetNumSpiesCaptured = function() return #caught end,
  GetNthCapturedSpy = function(_, owner, i)
   assert(owner == id, "ask the captor for its own list"); return caught[i + 1]
  end,
  GetNumSpiesOffMap = function() return #travelling end,
  GetNthOffMapSpy = function(_, owner, i)
   assert(owner == US, "ask about our own Spies"); return travelling[i + 1]
  end,
 }
 return { GetID = function() return id end, GetDiplomacy = function() return diplomacy end }
end
local function state(players)
 local chunk = assert(loadstring("return {" .. entries .. "\n}"))
 setfenv(chunk, setmetatable({
  pid = US, player = players[1],
  Game = { GetPlayers = function() return players end },
  try = function(fn, fallback)
   local ok, value = pcall(fn)
   if ok then return value end
   return fallback
  end,
 }, { __index = _G }))
 return chunk()
end
local none = state({ person(US, {}, {}), person(MALI, {}, {}) })
assert(none.spies_travelling == 0 and none.spies_captured == 0, "nobody is away")
local ours, theirs = { OwningPlayer = US }, { OwningPlayer = ROME }
local got = state({
 person(US, { theirs }, { { ReturnTurn = 153 }, { ReturnTurn = -1 }, { ReturnTurn = 154 } }),
 person(MALI, { theirs, ours }, {}), person(ROME, { ours }, {}),
})
assert(got.spies_travelling == 2, "one with no return turn is not on its way")
assert(got.spies_captured == 2, "ours in each rival's hands, and no Spy we hold ourselves")
local quiet = person(US, {}, {}); quiet:GetDiplomacy().GetNumSpiesOffMap = nil
got = state({ quiet, person(MALI, { ours }, {}) })
assert(got.spies_travelling == nil and got.spies_captured == 1,
 "a build that cannot say leaves the one out and keeps the other")
print("spies away: travelling and captured, ours alone")
