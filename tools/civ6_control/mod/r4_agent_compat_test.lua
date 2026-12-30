-- Round 4 CivvisControlAgent.lua compatibility tests:
--   1. UTF-8 safe truncation helper (CivvisK.utf8Clip) never splits multi-byte CJK/Cyrillic.
--   2. MPH deleted DiplomaticActions (NO_FRIENDSHIP=1) blocked by CivvisK.diploActionAvailable.
--   3. MPH UI-only trade ban helper (CivvisK.tradeBanned) & exported no_trading_* fields.
--   4. Custom civ unique replacement export (`b`) & player-scoped CivvisMenus.resolveUnique.
--   5. Workable 4th Ring (CITY_MAX_BUY_PLOT_RANGE = 4) in cityMenuStamp.
--   6. Event-driven CivvisTiles.dirtyResources (Atelier / Meteors Spawn Iron / Harvest).
--   7. Host-offered CommemorationTypes export (`offered_dedications`).

local f = assert(io.open("tools/civ6_control/mod/CivvisControlAgent.lua", "r"))
local src = f:read("*a")
f:close()

-- Extract CivvisK.utf8Clip / diploActionAvailable / tradeBanned
local function loadSnippet(pattern, env)
    local block = assert(src:match(pattern), "missing block: " .. pattern)
    local chunk = assert(loadstring(block))
    setfenv(chunk, env)
    chunk()
end

-- 1. UTF-8 safe clipping
do
    local env = { CivvisK = {}, tostring = tostring }
    loadSnippet("(CivvisK%.utf8Clip = function.-end;)", env)
    -- 3-byte Chinese characters: "中文测试" = 12 bytes
    local cn = "\228\184\173\230\150\135\230\181\139\232\175\149"
    assert(env.CivvisK.utf8Clip(cn, 12) == cn, "exact-fit CJK preserved")
    assert(env.CivvisK.utf8Clip(cn, 7) == "\228\184\173\230\150\135", "7 bytes must step back to 6-byte char boundary")
    assert(env.CivvisK.utf8Clip(cn, 8) == "\228\184\173\230\150\135", "8 bytes must step back to 6-byte char boundary")
    assert(env.CivvisK.utf8Clip(cn, 9) == "\228\184\173\230\150\135\230\181\139", "9 bytes keeps 3 chars")
    -- Verify raw :sub(1, 120|160|240) sites are gone
    assert(not src:find(":sub(1, 240)", 1, true), "no raw :sub(1, 240) left")
    assert(not src:find(":sub(1, 160)", 1, true), "no raw :sub(1, 160) left")
    assert(not src:find(":sub(1, 120)", 1, true), "no raw :sub(1, 120) left")
end

-- 2. MPH NO_FRIENDSHIP deleted DiplomaticActions guard
do
    local cfg = {}
    local env = {
        CivvisK = {},
        pcall = pcall, type = type,
        GameConfiguration = { GetValue = function(k) return cfg[k] end },
        GameInfo = {
            DiplomaticActions = {
                DIPLOACTION_MAKE_PEACE = { DiplomaticActionType = "DIPLOACTION_MAKE_PEACE" },
                DIPLOACTION_DIPLOMATIC_DELEGATION = { DiplomaticActionType = "DIPLOACTION_DIPLOMATIC_DELEGATION" },
            },
        },
    }
    loadSnippet("(CivvisK%.tradeBanned = function.-end;)", env)
    loadSnippet("(CivvisK%.diploActionAvailable = function.-end;)", env)
    local diplo = {
        IsDiplomaticActionValid = function(_, action)
            if action == "DIPLOACTION_THROW" then error("unreadable gate") end
            if action == "DIPLOACTION_DECLARE_FRIENDSHIP" then return nil end
            return true
        end,
    }
    assert(env.CivvisK.diploActionAvailable(diplo, "DIPLOACTION_DECLARE_FRIENDSHIP", 2) == false,
        "deleted DiplomaticActions row must return false")
    assert(env.CivvisK.diploActionAvailable(diplo, "DIPLOACTION_DIPLOMATIC_DELEGATION", 2) == true,
        "present valid DiplomaticActions row must return true")
    env.GameInfo.DiplomaticActions.DIPLOACTION_THROW = { DiplomaticActionType = "DIPLOACTION_THROW" }
    assert(env.CivvisK.diploActionAvailable(diplo, "DIPLOACTION_THROW", 2) == true,
        "throwing IsDiplomaticActionValid on present row still asks")
    env.GameInfo.DiplomaticActions.DIPLOACTION_DECLARE_FRIENDSHIP = { DiplomaticActionType = "DIPLOACTION_DECLARE_FRIENDSHIP" }
    cfg.NO_FRIENDSHIP = 1
    assert(env.CivvisK.diploActionAvailable(diplo, "DIPLOACTION_DECLARE_FRIENDSHIP", 2) == false,
        "MPH NO_FRIENDSHIP=1 must block friendship even if row exists")
end

-- 3. Custom civ unique replacement lookup & resolveUnique
do
    local function iter(list)
        return function()
            local i = 0
            return function() i = i + 1; return list[i] end
        end
    end
    local CUSTOM_UNIT = "UNIT" .. "_MOD_SWORD"
    local CUSTOM_TRAIT = "TRAIT_CIVILIZATION_" .. CUSTOM_UNIT
    local env = {
        CivvisMenus = { _replaces = setmetatable({}, { __mode = "k" }) },
        pcall = pcall, next = next, type = type,
        try = function(fn, default) local ok, v = pcall(fn); return ok and v or default end,
        PlayerConfigurations = {
            [1] = {
                GetCivilizationTypeName = function() return "CIVILIZATION_CHINA" end,
                GetLeaderTypeName = function() return "LEADER_QIN" end,
            },
            [2] = {
                GetCivilizationTypeName = function() return "CIVILIZATION_ROME" end,
                GetLeaderTypeName = function() return "LEADER_TRAJAN" end,
            },
        },
        GameInfo = {
            UnitReplaces = iter({ { CivUniqueUnitType = CUSTOM_UNIT, ReplacesUnitType = "UNIT_SWORDSMAN" } }),
            Units = { [CUSTOM_UNIT] = { TraitType = CUSTOM_TRAIT } },
            CivilizationTraits = iter({ { CivilizationType = "CIVILIZATION_CHINA", TraitType = CUSTOM_TRAIT } }),
            LeaderTraits = iter({}),
            Types = {
                UNIT_SWORDSMAN = { Kind = "KIND_UNIT", Hash = 100 },
                [CUSTOM_UNIT] = { Kind = "KIND_UNIT", Hash = 999 },
            },
        },
    }
    loadSnippet("(CivvisMenus%.replacesBase = function.-end;)", env)
    loadSnippet("(CivvisMenus%.resolveUnique = function.-end;)", env)

    assert(env.CivvisMenus.replacesBase(CUSTOM_UNIT, "UnitReplaces", "CivUniqueUnitType", "ReplacesUnitType") == "UNIT_SWORDSMAN",
        "replacesBase must return replaced stock unit")
    assert(env.CivvisMenus.replacesBase("UNIT_SWORDSMAN", "UnitReplaces", "CivUniqueUnitType", "ReplacesUnitType") == nil,
        "stock unit must return nil base")

    local uRow, uName = env.CivvisMenus.resolveUnique(1, "UNIT_SWORDSMAN", env.GameInfo.Types.UNIT_SWORDSMAN)
    assert(uName == CUSTOM_UNIT and uRow.Hash == 999, "China must resolve UNIT_SWORDSMAN -> custom unique unit")

    local rRow, rName = env.CivvisMenus.resolveUnique(2, "UNIT_SWORDSMAN", env.GameInfo.Types.UNIT_SWORDSMAN)
    assert(rName == "UNIT_SWORDSMAN" and rRow.Hash == 100, "Rome without trait keeps UNIT_SWORDSMAN")
end

-- 4. Source checks for MPH exports, Workable 4th Ring span, dirtyResources, offered_dedications
assert(src:find("no_trading_all", 1, true) and src:find("no_trading_luxuries", 1, true)
    and src:find("no_trading_captives", 1, true), "must export all MPH trade ban flags")
assert(src:find("CITY_MAX_BUY_PLOT_RANGE", 1, true), "cityMenuStamp must honor CITY_MAX_BUY_PLOT_RANGE")
assert(src:find("ResourceAddedToMap", 1, true) and src:find("dirtyResources", 1, true),
    "CivvisTiles must track dynamic resource events in dirtyResources")
assert(src:find("offered_dedications", 1, true), "exportState must export host offered_dedications")

print("r4_agent_compat_test: all assertions passed")
