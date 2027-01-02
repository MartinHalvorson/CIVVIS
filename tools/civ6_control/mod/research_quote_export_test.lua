-- Execute the shipped quote helper and export loop, not a parallel exporter.
-- Primary contract: TechTree.lua:1112/1114 costs and progress for every node.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local function stub()
 return setmetatable({}, {
  __index = function() return stub() end,
  __call = function() return stub() end,
  __newindex = function() end,
 })
end
setmetatable(_G, { __index = function() return stub() end })
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local menus = assert(rawget(_G, "CivvisMenus"))
local modeReads, shuffled = 0, false
GameConfiguration = { GetValue = function(key)
 if key == "GAMEMODE_TREE_RANDOMIZER" then modeReads = modeReads + 1 end
 return shuffled
end }
GameCapabilities = { HasCapability = function() return false end }
GameInfo = { Capabilities = {} }
assert(type(menus.research_quote) == "function", "production quote helper missing")
local cost, progress = 150, 70
local techs = {
 GetResearchCost = function(_, index) assert(index == 2); return cost end,
 GetResearchProgress = function(_, index) assert(index == 2); return progress end,
}
local row = { Index = 2, Hash = 987654, TechnologyType = "TECH_RADIO" }
local quote = assert(menus.research_quote(techs, row))
assert(quote.t == "TECH_RADIO" and quote.c == 150 and quote.p == 70)
-- Quotes already carry host-adjusted costs/progress: never apply a boost or
-- a speed multiplier in the bridge. Zero and progress above cost are facts.
cost, progress = 0, 0
quote = assert(menus.research_quote(techs, row))
assert(quote.c == 0 and quote.p == 0)
cost, progress = 10, 20
assert(menus.research_quote(techs, row).p == 20)
for _, bad in ipairs({ -1, math.huge, -math.huge, "unknown" }) do
 cost, progress = bad, 0
 assert(menus.research_quote(techs, row) == nil)
 cost, progress = 100, bad
 assert(menus.research_quote(techs, row) == nil)
end
cost, progress = 0/0, 0
assert(menus.research_quote(techs, row) == nil)
cost, progress = 100, 0/0
assert(menus.research_quote(techs, row) == nil)
assert(menus.research_quote(nil, row) == nil)
assert(menus.research_quote({}, row) == nil)
techs.GetResearchCost = function() error("unavailable") end
assert(menus.research_quote(techs, row) == nil)

-- Run the exact state-export loop with a completed tech, a boosted pending
-- tech, a locked pending tech, and an unsupported node. Non-current nodes
-- must cross too; HasBoost is not a discount to subtract again.
local rows = {
 { Index = 1, TechnologyType = "TECH_MINING" },
 { Index = 2, TechnologyType = "TECH_RADIO" },
 { Index = 3, TechnologyType = "TECH_ADVANCED_FLIGHT" },
 { Index = 4, TechnologyType = "TECH_FLIGHT" },
}
techs = {
 HasTech = function(_, index) return index == 1 end,
 HasBoostBeenTriggered = function(_, index) return index == 2 end,
 GetResearchCost = function(_, index)
  if index == 4 then error("unsupported node") end
  return index * 100
 end,
 GetResearchProgress = function(_, index) return index * 30 end,
 CanResearch = function() error("locked nodes must still be quoted") end,
}
local block = assert(source:match("(local techs, civics = %{%}, %{%};.-)\n\tlocal research, research_progress;"))
local env = setmetatable({
 try = function(fn, fallback) local ok, value = pcall(fn); if ok then return value end; return fallback end,
 player = { GetTechs = function() return techs end },
 CivvisMenus = menus,
 GameInfo = { Technologies = function()
  local i = 0; return function() i = i + 1; return rows[i] end
 end },
}, { __index = _G })
local export = assert(loadstring(block .. "\nreturn techs, boosted_techs, research_quotes"))
setfenv(export, env)
modeReads = 0
local completed, boosted, quotes = export()
assert(modeReads == 1, "read the mode once for the entire price list")
assert(#completed == 1 and completed[1] == "TECH_MINING")
assert(#boosted == 1 and boosted[1] == "TECH_RADIO")
assert(#quotes == 2 and quotes[1].t == "TECH_RADIO" and quotes[2].t == "TECH_ADVANCED_FLIGHT")
assert(quotes[1].c == 200 and quotes[1].p == 60)
assert(quotes[2].c == 300 and quotes[2].p == 90)
assert(source:find("research_quotes = research_quotes,", 1, true), "quote list is not wired to the state event")
-- The future era hides its technologies in an ordinary game too. Their drawn
-- price stays unread. An earned Eureka is announced by name and crosses.
techs.IsTechRevealed = function(_, i) return i == 3 end
local priced = {}
local costOf = techs.GetResearchCost
techs.GetResearchCost = function(t, i) priced[#priced + 1] = i; return costOf(t, i) end
completed, boosted, quotes = export()
assert(#quotes == 1 and quotes[1].t == "TECH_ADVANCED_FLIGHT" and quotes[1].c == 300)
assert(table.concat(priced) == "3", "the price of a hidden technology was read")
assert(#boosted == 1 and boosted[1] == "TECH_RADIO")
techs.GetResearchCost = costOf
-- Shuffle must not reveal a hidden target through an earned Eureka. A
-- missing live visibility answer is insufficient to read prices or boosts.
shuffled = true
local seen, boostReads = {}, {}
techs.IsTechRevealed = function(_, i)
 seen[i] = (seen[i] or 0) + 1
 if i == 4 then error("visibility unavailable") end
 return i == 3
end
techs.HasBoostBeenTriggered = function(_, i) boostReads[#boostReads+1] = i; return true end
completed, boosted, quotes = export()
assert(#completed == 1 and #boosted == 1 and boosted[1] == "TECH_ADVANCED_FLIGHT")
assert(#quotes == 1 and quotes[1].t == "TECH_ADVANCED_FLIGHT")
assert(seen[2] == 1 and seen[3] == 1 and seen[4] == 1 and table.concat(boostReads) == "3")
shuffled = false
techs = nil
completed, boosted, quotes = export()
assert(#completed == 0 and #boosted == 0 and #quotes == 0)

-- CivicsTree.lua:1288-1289. Ask for progress only on earned, unfinished
-- Inspirations. A failed progress read must not lose the boost itself.
local culture_block = assert(source:match("(local inspiration_progress;.-)\n\tlocal civic, civic_progress;"))
local civic_export = assert(loadstring(
 "local civics, boosted_civics = {}, {}; local shuffle = CivvisMenus.treeShuffled();\n" .. culture_block ..
 "\nreturn civics, boosted_civics, inspiration_progress"))
local culture_rows = {
 { Index = 1, CivicType = "CIVIC_CODE_OF_LAWS" },
 { Index = 2, CivicType = "CIVIC_MYSTICISM" },
 { Index = 3, CivicType = "CIVIC_DIGITAL_DEMOCRACY" },
 { Index = 4, CivicType = "CIVIC_FEUDALISM" },
 { Index = 5, CivicType = "CIVIC_RECORDED_HISTORY" },
}
local reads = {}
local culture = {
 HasCivic = function(_, i) return i == 1 end,
 HasBoostBeenTriggered = function(_, i) return i ~= 2 end,
 GetCulturalProgress = function(_, i)
  reads[#reads + 1] = i
  if i == 4 then error("progress unavailable") end
  return i == 3 and 717 or 0
 end,
}
env.player.GetCulture = function() return culture end
env.GameInfo.Civics = function()
 local i = 0; return function() i = i + 1; return culture_rows[i] end
end
setfenv(civic_export, env)
local civics, inspired, bank = civic_export()
assert(#civics == 1 and civics[1] == "CIVIC_CODE_OF_LAWS")
assert(#inspired == 3 and inspired[2] == "CIVIC_FEUDALISM")
assert(table.concat(reads, ",") == "3,4,5")
assert(bank.CIVIC_DIGITAL_DEMOCRACY == 717 and bank.CIVIC_RECORDED_HISTORY == 0)
assert(bank.CIVIC_FEUDALISM == nil)
shuffled, reads = true, {}
culture.IsCivicRevealed = function(_, i) return i == 3 end
civics, inspired, bank = civic_export()
assert(#civics == 1 and #inspired == 1 and inspired[1] == "CIVIC_DIGITAL_DEMOCRACY")
assert(table.concat(reads) == "3" and bank.CIVIC_DIGITAL_DEMOCRACY == 717)
reads, culture.IsCivicRevealed = {}, nil
civics, inspired, bank = civic_export()
assert(#civics == 1 and #inspired == 0 and #reads == 0 and bank == nil)
shuffled = false
assert(source:find("inspiration_progress = inspiration_progress,", 1, true))
for _, bad in ipairs({ -1, 0/0, math.huge, "unknown" }) do
 culture.GetCulturalProgress = function() return bad end
 civics, inspired, bank = civic_export()
 assert(#inspired == 3 and bank == nil)
end
culture = nil
civics, inspired, bank = civic_export()
assert(#civics == 0 and #inspired == 0 and bank == nil)
print("native research quote export checks passed")
