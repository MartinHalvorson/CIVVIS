-- The planner is told how many policy slots of each kind the host shows, so that a
-- government another mod added still has a deck.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua", "r"))
local source = file:read("*a"); file:close()
local start = assert(source:find("CivvisPolicy.slotType = function", 1, true))
local finish = assert(source:find("CivvisPolicy.availableNames = function", start, true))
CivvisPolicy = {}
GameInfo = { GovernmentSlots = {
	SLOT_MILITARY = { AllowsAnyPolicy = false }, SLOT_ECONOMIC = { AllowsAnyPolicy = 0 },
	SLOT_WILDCARD = { AllowsAnyPolicy = true }, SLOT_MOD_ANY = { AllowsAnyPolicy = 1 },
	SLOT_MOD_SENATE = { AllowsAnyPolicy = false },
} }
assert(loadstring(source:sub(start, finish - 1)))()
local function told(...)
	local details = {}
	for i, kind in ipairs({ ... }) do details[i] = { slot = i - 1, slot_type = kind ~= "?" and kind or nil } end
	local result = CivvisPolicy.slotTypes(details)
	if result == nil then return nil end
	local names = {}
	for kind, count in pairs(result) do names[#names + 1] = kind .. "=" .. count end
	table.sort(names)
	return table.concat(names, " ")
end
assert(told("SLOT_MILITARY", "SLOT_ECONOMIC", "SLOT_MILITARY", "SLOT_WILDCARD")
	== "SLOT_ECONOMIC=1 SLOT_MILITARY=2 SLOT_WILDCARD=1")
assert(told("SLOT_GREAT_PERSON", "SLOT_MOD_ANY", "SLOT_WILDCARD") == "SLOT_WILDCARD=3", "a slot for any card is a wildcard")
assert(told("SLOT_MOD_SENATE") == "SLOT_MOD_SENATE=1", "another mod's kind keeps its own name")
assert(told("?", "SLOT_ECONOMIC") == "SLOT_ECONOMIC=1", "a slot the game does not name is left out")
assert(told() == nil and told("?") == nil, "an empty table would be written as a list")
assert(source:find(
	"policy_slot_types = CivvisPolicy.slotTypes(CivvisPolicy.besideGolden(player, pcult, policy_slot_details))", 1, true), "it is on the board")
print("policy slot kinds: passed")
