-- Execute the shipped civic_tree helper and verify fog-safe export contract
-- (CivilopediaPage_Civic.lua:15/45: GetActiveCivicNodes + IsCivicRevealed + CanProgress).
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
assert(type(menus.civic_tree) == "function", "civic_tree helper missing")

local rows = {
 [0] = { Index = 0, CivicType = "CIVIC_CODE_OF_LAWS" },
 [3] = { Index = 3, CivicType = "CIVIC_CRAFTSMANSHIP" },
 [6] = { Index = 6, CivicType = "CIVIC_EARLY_EMPIRE" },
 [9] = { Index = 9, CivicType = "CIVIC_HIDDEN_SHUFFLED" },
}
GameInfo = { Civics = rows }
local nodes = {
 { CivicType = 6, PrereqCivicTypes = { 3, 0 } },
 { CivicType = 0, PrereqCivicTypes = {} },
 { CivicType = 3, PrereqCivicTypes = { 0 } },
 { CivicType = 9, PrereqCivicTypes = { 0 } },
}
Game = { GetCulture = function() return { GetActiveCivicNodes = function() return nodes end } end }
local hidden = { [9] = true }
local reads = {}
local culture = {
 IsCivicRevealed = function(_, index) reads[index] = (reads[index] or 0) + 1; return not hidden[index] end,
 CanProgress = function(_, index) return index == 3 end,
}
local tree = assert(menus.civic_tree(culture))
assert(reads[0] == 1 and reads[3] == 1, "observe repeated prerequisites once per tree")
assert(#tree == 3 and tree[1].t == "CIVIC_CODE_OF_LAWS" and tree[2].t == "CIVIC_CRAFTSMANSHIP")
assert(#tree[1].requires == 0 and tree[1].can_progress == false)
assert(tree[2].can_progress == true)
assert(tree[3].t == "CIVIC_EARLY_EMPIRE" and tree[3].can_progress == false)
assert(#tree[3].requires == 2 and tree[3].requires[1] == "CIVIC_CODE_OF_LAWS" and tree[3].requires[2] == "CIVIC_CRAFTSMANSHIP")
-- An unrevealed prerequisite must not escape through a revealed successor.
hidden[3] = true
tree = assert(menus.civic_tree(culture))
assert(#tree == 1 and tree[1].t == "CIVIC_CODE_OF_LAWS")
hidden[3] = nil
-- An unresolved prerequisite omits its entire row, never a shortened graph.
nodes[1].PrereqCivicTypes = { 100 }
tree = assert(menus.civic_tree(culture))
assert(#tree == 2)
-- Unknown legality is omitted rather than fabricated as false.
culture.CanProgress = function() error("unsupported") end
tree = assert(menus.civic_tree(culture))
assert(tree[1].can_progress == nil)
assert(menus.civic_tree(nil) == nil)
culture.IsCivicRevealed = function() error("unsupported") end
assert(menus.civic_tree(culture) == nil)
Game.GetCulture = function() error("unavailable") end
assert(menus.civic_tree(culture) == nil)
assert(source:find("civic_tree = CivvisK.breathe(CivvisMenus.civic_tree(pculture, civicVisible)),", 1, true), "civic_tree observation is not wired to state")
print("native revealed civic tree export checks passed")
