-- Execute the shipped rival entry: the tourist tooltip is recorded every fifth
-- turn, trimmed, and its absence costs nothing else.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local entries = assert(source:match("(\n\t\t\t\ttourists_visiting_us = .-)\n\t\t\t\t%-%- The rival's Era Score"))
local ledger = assert(source:match("(CivvisK%.ledgerText = function%(text, most%).-\nend;)"))
local function row(turn, culture, embedded)
 local chunk = assert(loadstring(ledger .. "\nreturn {" .. entries .. "\n}"))
 setfenv(chunk, setmetatable({
  CivvisK = {}, cfg = { SoloEmbedded = embedded },
  pid = 0, otherId = 3,
  Game = { GetCurrentGameTurn = function() return turn end },
  Players = { [0] = { GetCulture = function() return culture end } },
  try = function(fn, fallback)
   local ok, value = pcall(fn)
   if ok then return value end
   return fallback
  end,
 }, { __index = _G }))
 return chunk()
end
local asked = 0
local culture = {
 GetTouristsFrom = function(_, other) assert(other == 3); return 12 end,
 GetTouristsFromTooltip = function(_, other)
  assert(other == 3, "ask about this rival"); asked = asked + 1
  return "[ICON_Tourism] Tourism: 40 (current)[NEWLINE][ICON_Tourism] Tourism: 4900 (lifetime)[NEWLINE]"
   .. "[NEWLINE]Religious [ICON_Tourism] Tourism Reduced -50% for Enlightenment"
 end,
}
local got = row(150, culture)
assert(got.tourists_visiting_us == 12)
assert(got.tourists_sources == "Tourism: 40 (current)\n Tourism: 4900 (lifetime)\n\nReligious Tourism Reduced -50% for Enlightenment",
 "keep the amounts and their names: " .. tostring(got.tourists_sources))
got = row(151, culture)
assert(got.tourists_visiting_us == 12 and got.tourists_sources == nil and asked == 1,
 "between those turns the host is not even asked")
got = row(150, culture, true)
assert(got.tourists_visiting_us == 12 and got.tourists_sources == nil and asked == 1,
 "the engine inside the mod has no reader for the text")
got = row(150, { GetTouristsFrom = function() return 7 end })
assert(got.tourists_visiting_us == 7 and got.tourists_sources == nil,
 "a build without the tooltip still gives the count")
culture.GetTouristsFromTooltip = function() return string.rep("x", 2000) end
assert(#row(150, culture).tourists_sources == 800, "bounded")
print("tourist sources: every fifth turn, trimmed, bounded, and never at the count's expense")
