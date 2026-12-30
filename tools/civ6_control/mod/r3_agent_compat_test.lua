-- Round 3 CivvisControlAgent.lua compatibility & register-budget regression tests.
-- Run from the repository root under Lua 5.1.
local function readFile(path)
	local f = assert(io.open(path, "r"), "cannot open " .. path)
	local text = f:read("*a")
	f:close()
	return text
end

local src = readFile("tools/civ6_control/mod/CivvisControlAgent.lua")
local passed = 0
local function check(name, cond, detail)
	assert(cond, name .. (detail and (": " .. tostring(detail)) or ""))
	passed = passed + 1
end

-- 1. Register reclamation: menuCatalogCache, menuYieldCache, aheadNum, aheadBool moved off file-scope locals.
check("no_local_menuCatalogCache", not src:find("local menuCatalogCache", 1, true))
check("no_local_menuYieldCache", not src:find("local menuYieldCache", 1, true))
check("no_local_aheadNum", not src:find("local function aheadNum", 1, true))
check("no_local_aheadBool", not src:find("local function aheadBool", 1, true))

-- 2. CivvisMenus.catalog guards nil Hash and flags Spy units & integer-1 booleans.
check("catalog_guards_hash_and_spy",
	src:find("row.Hash ~= nil and (row.MakeTradeRoute == true or row.MakeTradeRoute == 1", 1, true) ~= nil
	and src:find("row.Spy == true or row.Spy == 1", 1, true) ~= nil)

-- 3. Intra-turn readAhead fingerprints track governor promotions, pantheon, and X-wrap seam distance.
check("empire_stamps_governor_points_spent", src:find("GetGovernorPointsSpent", 1, true) ~= nil)
check("empire_stamps_pantheon", src:find('"Pn" .. aheadNum', 1, true) ~= nil)
check("city_stamp_wraps_x_seam", src:find("if mapW and mapW > 6 and dx > mapW / 2 then dx = mapW - dx; end", 1, true) ~= nil)

-- 4. Base Game Great Writing evacuation defaults loyalty to 100 when GetCulturalIdentity is absent.
check("writing_evac_base_game_loyalty",
	src:find("dest.GetCulturalIdentity and dest:GetCulturalIdentity():GetLoyalty() or 100", 1, true) ~= nil)

-- 5. Deal token parser accepts modded resource names with digits or lowercase characters.
check("deal_token_accepts_digits",
	src:find('string.match(token, "^([%w_]+)(.*)$")', 1, true) ~= nil)
do
	local name, rest = string.match("RESOURCE_RESOURCEFUL2_OAK=1@30", "^([%w_]+)(.*)$")
	check("deal_token_digit_match", name == "RESOURCE_RESOURCEFUL2_OAK" and rest == "=1@30", tostring(name) .. "/" .. tostring(rest))
end

-- 6. YAGM governor promotion fallback checks CanEarnPromotion on wanted before returning nil.
check("yagm_governor_checks_can_earn_wanted",
	src:find("if wRow and governors:CanEarnPromotion(governor.Hash, wRow.Hash) then return nil; end", 1, true) ~= nil)

-- 7. BBM/BBS Lake Victoria exports lk even when terrain is Grassland (water == false).
check("lake_victoria_lk_export",
	src:find("lk = shared.lake or nil,", 1, true) ~= nil)

-- 8. World Congress penalty candidates exclude own teammates in Team games.
check("wc_excludes_own_team",
	src:find("ownTeam == nil or otherTeam == nil or otherTeam ~= ownTeam", 1, true) ~= nil)

-- 9. Sparse major player IDs (YnAMP TSL / WorldBuilder) allocate max(id + 1).
check("sparse_major_ids_allocated",
	src:find("if type(id) == \"number\" and id + 1 > best then best = id + 1; end", 1, true) ~= nil)

print("r3_agent_compat_test: " .. passed .. " checks passed")
