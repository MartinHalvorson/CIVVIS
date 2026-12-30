-- Zero-anarchy government upgrades for a rival, tailored to its specialty.
-- Civ VI's own AI often adopts a sub-optimal government on a tier (such as
-- Autocracy or Oligarchy for a peaceful builder, or Fascism after Ideology)
-- or fails to move up cleanly through Tier 1 -> 2 -> 3 -> 4.
--
-- Every check mirrors the shipped government screen and launch bar:
--   Base/Assets/UI/Screens/GovernmentScreen.lua:589-600,859-930,2250-2255,2334
--     (`CanChangeGovernmentAtAll`, `GovernmentChangeMade`, `CivicCompletedThisTurn`,
--      `GetCostToUnlockPolicies`, `GetCurrentGovernment`, `IsGovernmentUnlocked`,
--      `GetAnarchyTurns` by `.Index`, `RequestChangeGovernment` by `.Hash`)
--   Base/Assets/UI/LaunchBar.lua:58 (`IsInAnarchy`)
--   Base/Assets/Gameplay/Data/Governments.xml:20-29
--   DLC/Expansion2/Data/Expansion2_Governments.xml:10,68-70 (`Tier4` governments)
--
-- Only governments this rival has legally unlocked, only during a free change
-- window (civic completed this turn or no active government), and ONLY when
-- `GetAnarchyTurns(row.Index) == 0` so no switch can ever trigger Anarchy.
local governmentTiers = {
    GOVERNMENT_CHIEFDOM = 0,
    GOVERNMENT_AUTOCRACY = 1, GOVERNMENT_OLIGARCHY = 1, GOVERNMENT_CLASSICAL_REPUBLIC = 1,
    GOVERNMENT_MONARCHY = 2, GOVERNMENT_THEOCRACY = 2, GOVERNMENT_MERCHANT_REPUBLIC = 2,
    GOVERNMENT_FASCISM = 3, GOVERNMENT_COMMUNISM = 3, GOVERNMENT_DEMOCRACY = 3,
    GOVERNMENT_CORPORATE_LIBERTARIANISM = 4, GOVERNMENT_DIGITAL_DEMOCRACY = 4,
    GOVERNMENT_SYNTHETIC_TECHNOCRACY = 4,
}

-- Per-lane score table (tier * 100 + specialty preference). Tier 4 governments
-- that impose a penalty harmful to a specialty (Corporate Libertarianism -10%
-- Science, Synthetic Technocracy -10% Tourism, Digital Democracy -3 Combat)
-- sit below Tier 3 so a rival already in its optimal Tier 3 stays put, while
-- still upgrading out of Tier 2 if unlocked early.
local governmentScores = {
    moonshot = {
        GOVERNMENT_CLASSICAL_REPUBLIC = 130, GOVERNMENT_AUTOCRACY = 120, GOVERNMENT_OLIGARCHY = 110,
        GOVERNMENT_MERCHANT_REPUBLIC = 230, GOVERNMENT_THEOCRACY = 220, GOVERNMENT_MONARCHY = 210,
        GOVERNMENT_COMMUNISM = 330, GOVERNMENT_DEMOCRACY = 320, GOVERNMENT_FASCISM = 310,
        GOVERNMENT_SYNTHETIC_TECHNOCRACY = 430, GOVERNMENT_DIGITAL_DEMOCRACY = 260,
        GOVERNMENT_CORPORATE_LIBERTARIANISM = 250,
    },
    tourist = {
        GOVERNMENT_CLASSICAL_REPUBLIC = 130, GOVERNMENT_AUTOCRACY = 120, GOVERNMENT_OLIGARCHY = 110,
        GOVERNMENT_MERCHANT_REPUBLIC = 230, GOVERNMENT_THEOCRACY = 220, GOVERNMENT_MONARCHY = 210,
        GOVERNMENT_DEMOCRACY = 330, GOVERNMENT_COMMUNISM = 320, GOVERNMENT_FASCISM = 310,
        GOVERNMENT_DIGITAL_DEMOCRACY = 430, GOVERNMENT_CORPORATE_LIBERTARIANISM = 260,
        GOVERNMENT_SYNTHETIC_TECHNOCRACY = 250,
    },
    swing = {
        GOVERNMENT_CLASSICAL_REPUBLIC = 130, GOVERNMENT_AUTOCRACY = 120, GOVERNMENT_OLIGARCHY = 110,
        GOVERNMENT_MONARCHY = 230, GOVERNMENT_MERCHANT_REPUBLIC = 220, GOVERNMENT_THEOCRACY = 210,
        GOVERNMENT_DEMOCRACY = 330, GOVERNMENT_COMMUNISM = 320, GOVERNMENT_FASCISM = 310,
        GOVERNMENT_DIGITAL_DEMOCRACY = 430, GOVERNMENT_SYNTHETIC_TECHNOCRACY = 420,
        GOVERNMENT_CORPORATE_LIBERTARIANISM = 250,
    },
    holy = {
        GOVERNMENT_CLASSICAL_REPUBLIC = 130, GOVERNMENT_AUTOCRACY = 120, GOVERNMENT_OLIGARCHY = 110,
        GOVERNMENT_THEOCRACY = 230, GOVERNMENT_MERCHANT_REPUBLIC = 220, GOVERNMENT_MONARCHY = 210,
        GOVERNMENT_COMMUNISM = 330, GOVERNMENT_DEMOCRACY = 320, GOVERNMENT_FASCISM = 310,
        GOVERNMENT_DIGITAL_DEMOCRACY = 430, GOVERNMENT_SYNTHETIC_TECHNOCRACY = 420,
        GOVERNMENT_CORPORATE_LIBERTARIANISM = 250,
    },
    siege = {
        GOVERNMENT_OLIGARCHY = 130, GOVERNMENT_AUTOCRACY = 120, GOVERNMENT_CLASSICAL_REPUBLIC = 110,
        GOVERNMENT_MONARCHY = 230, GOVERNMENT_THEOCRACY = 220, GOVERNMENT_MERCHANT_REPUBLIC = 210,
        GOVERNMENT_FASCISM = 330, GOVERNMENT_COMMUNISM = 320, GOVERNMENT_DEMOCRACY = 310,
        GOVERNMENT_CORPORATE_LIBERTARIANISM = 430, GOVERNMENT_SYNTHETIC_TECHNOCRACY = 260,
        GOVERNMENT_DIGITAL_DEMOCRACY = 250,
    },
    score = {
        GOVERNMENT_CLASSICAL_REPUBLIC = 130, GOVERNMENT_AUTOCRACY = 120, GOVERNMENT_OLIGARCHY = 110,
        GOVERNMENT_MERCHANT_REPUBLIC = 230, GOVERNMENT_MONARCHY = 220, GOVERNMENT_THEOCRACY = 210,
        GOVERNMENT_COMMUNISM = 330, GOVERNMENT_DEMOCRACY = 320, GOVERNMENT_FASCISM = 310,
        GOVERNMENT_SYNTHETIC_TECHNOCRACY = 430, GOVERNMENT_DIGITAL_DEMOCRACY = 420,
        GOVERNMENT_CORPORATE_LIBERTARIANISM = 250,
    },
}

local function governmentTier(row)
    if not row then return -1 end
    local parsed = row.Tier and tonumber(tostring(row.Tier):match("(%d+)$"))
    return parsed or governmentTiers[row.GovernmentType] or 0
end

local function governmentRank(row, scores)
    if not row then return -1 end
    return scores[row.GovernmentType] or (governmentTier(row) * 100)
end

-- The best legal, zero-anarchy government upgrade for `culture` under `lane`,
-- or nil when the rival's current government should stand.
local function bestGovernment(culture, lane)
    if not GameInfo.Governments then return nil end
    if read(culture, "IsInAnarchy") ~= false then return nil end
    if culture:CanChangeGovernmentAtAll() ~= true then return nil end
    if read(culture, "GovernmentChangeMade") ~= false then return nil end
    local currentIndex = culture:GetCurrentGovernment()
    -- Only -1 means no active government (GovernmentScreen.lua:2250-2255).
    local currentRow
    if currentIndex ~= -1 then
        if type(currentIndex) ~= "number" or currentIndex < 0 then return nil end
        currentRow = GameInfo.Governments[currentIndex]
        if not currentRow or culture:CivicCompletedThisTurn() ~= true then return nil end
        if read(culture, "GetCostToUnlockPolicies") ~= 0 then return nil end
    end
    local scores = governmentScores[lane] or governmentScores.score
    local currentRank = governmentRank(currentRow, scores)
    local best, bestRank, bestTier = nil, currentRank, governmentTier(currentRow)
    for row in GameInfo.Governments() do
        if row and row.Index ~= currentIndex and row.Hash
            and culture:IsGovernmentUnlocked(row.Hash) == true
            and read(culture, "GetAnarchyTurns", 1, row.Index) == 0 then
            local rank, tier = governmentRank(row, scores), governmentTier(row)
            if rank > bestRank or (best and rank == bestRank and (tier > bestTier
                or (tier == bestTier and row.Index < best.Index))) then
                best, bestRank, bestTier = row, rank, tier
            end
        end
    end
    return best
end

-- Returns `pending, governmentType`: `pending` is true only when a change was
-- accepted and `GetCurrentGovernment()` has not yet reflected the new slots on
-- this tick (so the caller skips stale-slot policy changes on the same tick).
local function chooseGovernment(id, lane)
    local player = Players[id]
    if not eligible(player) then return false end
    -- GovernmentScreen.lua:868 checks the player whose government will change.
    local ok, allowed = pcall(Game and Game.IsAllowStrategicCommands, id)
    if not ok or allowed ~= true then return false end
    local culture = player:GetCulture()
    if not (culture and culture.GetCurrentGovernment and culture.IsGovernmentUnlocked
        and culture.CanChangeGovernmentAtAll and culture.CivicCompletedThisTurn
        and culture.GetAnarchyTurns and culture.RequestChangeGovernment) then return false end
    local best = bestGovernment(culture, lane)
    if not best then return false end
    if not culture:RequestChangeGovernment(best.Hash) then return false end
    return culture:GetCurrentGovernment() ~= best.Index, best.GovernmentType
end

if localGame and ExposedMembers then
    ExposedMembers.CivvisRivalsGovernments = civvisGame and chooseGovernment or nil
end
