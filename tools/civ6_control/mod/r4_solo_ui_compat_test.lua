-- Round 4 Solo, Hotseat UI, AutoClose, Heartbeat, and HotseatView compatibility tests:
--   1. CivvisSoloSeat.lua / CivvisSolo.lua: district/city bombardments (target=-1) never cancel
--      sibling pending strikes; melee kills capture victim coordinates so queued ranged shots
--      still release even if UI purges the dead unit before the 5-beat peek.
--   2. CivvisSoloMark.lua: guardMenu() saves & restores RestartButton / MPH HelperButton;
--      LENS_LAYERS includes Empire_Details and Tourist_Tokens; More Lenses auto-applied
--      unit lenses are hidden and cleaned up without staying orphaned; Better Trade Screen
--      TradeRoutes hexes are cleared on return.
--   3. CivvisHotseatCover.lua: multi-human hotseat dealNote() scopes strictly to active viewer
--      with per-seat cursors and clears stale notes on human switch.
--   4. CivvisControlHeartbeat.lua: chains CQUI TopPanel wrapper before stock fallback.
--   5. CivvisControlAutoClose.lua: chains CQUI/BLI/BTT/REU/RealFixes/HD VFS replacements and
--      never dismisses Policy Change Reminder's ContinueWithoutChangingPoliciesPrompt via Esc.
--   6. CivvisHotseatView.lua: chains DL_WorldViewIconsManager / CQUI map layers before stock.

local function readFile(path)
    local f = assert(io.open(path, "r"))
    local s = f:read("*a")
    f:close()
    return s
end

local function mkEvent()
    local hs = {}
    local ev = {
        Add = function(fn) hs[#hs + 1] = fn end,
        Remove = function(fn)
            for i = #hs, 1, -1 do
                if hs[i] == fn then table.remove(hs, i) end
            end
        end,
        Fire = function(...)
            for _, fn in ipairs(hs) do fn(...) end
        end,
    }
    return setmetatable(ev, { __call = function(_, ...) ev.Fire(...) end })
end

-- 1. CivvisSoloSeat + CivvisSolo: ranged city bombardment (target=-1) & purged melee kill coords
do
    local soloSrc = readFile("tools/civ6_control/mod/CivvisSolo.lua")
    local seatSrc = readFile("tools/civ6_control/mod/CivvisSoloSeat.lua")
    local gameEvents, events, luaEvents = {}, {}, {}
    local X = { CivvisSoloSeats = { [1] = true } }
    local soloVictim = nil
    local soloEnv = {
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string, setmetatable = setmetatable, next = next,
        collectgarbage = function() return 100 end,
        GameEvents = setmetatable({}, { __index = function(_, k) gameEvents[k] = gameEvents[k] or mkEvent(); return gameEvents[k] end }),
        Events = setmetatable({}, { __index = function(_, k) events[k] = events[k] or mkEvent(); return events[k] end }),
        LuaEvents = setmetatable({}, { __index = function(_, k) luaEvents[k] = luaEvents[k] or mkEvent(); return luaEvents[k] end }),
        ExposedMembers = X,
        Game = { GetCurrentGameTurn = function() return 12 end, GetLocalPlayer = function() return 0 end },
        GameConfiguration = { GetStartTurn = function() return 1 end, IsAnyMultiplayer = function() return false end, GetValue = function() return nil end },
        Players = { [1] = { IsAI = function() return true end, IsAlive = function() return true end } },
        PlayerConfigurations = { [0] = { IsHuman = function() return true end }, [1] = { IsHuman = function() return false end } },
        PlayerManager = { GetAliveMajorIDs = function() return { 0, 1 } end },
        UnitManager = { GetUnit = function(_, id) return id == 55 and soloVictim or nil end },
        CivvisControlConfig = { SoloSeats = { 1 } },
    }
    soloEnv._G = soloEnv
    assert(setfenv(assert(loadstring(soloSrc, "=CivvisSolo.lua")), soloEnv))()

    -- Test A: city/district bombardment fires with target = -1 and defenderDistrict = 327682
    gameEvents.OnCombatOccurred.Fire(1, 10, 4, -1, -1, 327682)
    -- Test B: melee kill of unit 55 at (8, 9) while core still has the body
    soloVictim = { IsDead = function() return true end, IsDelayedDeath = function() return false end, GetX = function() return 8 end, GetY = function() return 9 end }
    gameEvents.OnCombatOccurred.Fire(1, 11, 4, 55, -1, -1)
    assert(type(X.CivvisSoloFights) == "table" and #X.CivvisSoloFights == 2)
    assert(X.CivvisSoloFights[2].killed == true and X.CivvisSoloFights[2].x == 8 and X.CivvisSoloFights[2].y == 9,
        "CivvisSolo must record victim coordinates on combat kill")

    -- Feed both fights into CivvisSoloSeat while UI has ALREADY purged unit 55 (GetUnit returns nil)
    local finished, released = {}, {}
    local seatEnv = {
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string, setmetatable = setmetatable, next = next,
        Events = setmetatable({}, { __index = function(_, k) return mkEvent() end }),
        LuaEvents = setmetatable({}, { __index = function(_, k) return mkEvent() end }),
        ExposedMembers = X,
        ContextPtr = { SetUpdate = function() end },
        Game = { GetCurrentGameTurn = function() return 12 end, GetLocalPlayer = function() return 1 end },
        GameConfiguration = { GetStartTurn = function() return 1 end },
        UnitManager = { GetUnit = function() return nil end }, -- UI already purged the dead unit!
        CivvisControlConfig = { SoloSeat = true, SoloSeats = { 1 }, Seat = 1 },
        CivvisFrames = {
            pendingStrikes = {
                [1] = { player = 1, unit = 10, turn = 12, x = 20, y = 21 },
                [2] = { player = 1, unit = 12, turn = 12, x = 20, y = 21 }, -- second archer on same city!
            },
            finishStrike = function(t) finished[#finished + 1] = t end,
            releaseKilledTarget = function(t, x, y) released[#released + 1] = string.format("%d:%d,%d", t, x, y) end,
        },
    }
    seatEnv._G = seatEnv
    assert(setfenv(assert(loadstring(seatSrc, "=CivvisSoloSeat.lua")), seatEnv))()

    -- Fight 1 (city bombardment target=-1): finishes ticket 1, MUST NOT release sibling ticket 2!
    seatEnv.CivvisSolo.fought(X.CivvisSoloFights[1])
    assert(#finished == 1 and finished[1] == 1, "ranged city bombardment must finish its own strike ticket")
    assert(#released == 0, "ranged city bombardment (target=-1) must NEVER release sibling strikes on city plot")

    -- Fight 2 (melee kill with UI body already nil): MUST still release queued ranged shots at (8,9)!
    seatEnv.CivvisSolo.fought(X.CivvisSoloFights[2])
    assert(#released == 1 and released[1] == "12:8,9", "purged melee kill must still release queued ranged shots via fight.x/y")
end

-- 2. CivvisControlHeartbeat.lua: chains CQUI TopPanel before stock fallback
do
    local hbSrc = readFile("tools/civ6_control/mod/CivvisControlHeartbeat.lua")
    local included = {}
    local hbEnv
    hbEnv = {
        assert = assert, ipairs = ipairs, pairs = pairs, pcall = pcall, print = print,
        tonumber = tonumber, tostring = tostring, type = type, math = math, table = table,
        string = string, setmetatable = setmetatable, next = next,
        include = function(name)
            included[#included + 1] = name
            if name == "toppanel_CQUI_expansion2" then
                hbEnv.LateInitialize = function() end
            end
        end,
        CivvisControlConfig = { RequireHarness = true, HarnessRun = "t" },
        GameConfiguration = { IsHotseat = function() return false end },
        ContextPtr = { SetUpdate = function() end, LookUpControl = function() return nil end },
        Events = setmetatable({}, { __index = function() return mkEvent() end }),
        LuaEvents = setmetatable({}, { __index = function() return mkEvent() end }),
        ExposedMembers = {},
        Automation = { GetTime = function() return 1 end, Log = function() end },
    }
    hbEnv._G = hbEnv
    assert(setfenv(assert(loadstring(hbSrc, "=CivvisControlHeartbeat.lua")), hbEnv))()
    assert(included[2] == "toppanel_CQUI_expansion2" and #included == 2,
        "Heartbeat must chain toppanel_CQUI_expansion2 and skip stock TopPanel when CQUI defines LateInitialize")
end

-- 3. CivvisControlAutoClose.lua: Policy Change Reminder prompt + mod chains
do
    local acSrc = readFile("tools/civ6_control/mod/CivvisControlAutoClose.lua")
    assert(acSrc:find("ContinueWithoutChangingPoliciesPrompt", 1, true), "AutoClose must guard ContinueWithoutChangingPoliciesPrompt")
    for _, modScript in ipairs({
        "DiplomacyActionView_Expansion2_BLI",
        "diplomacyactionview_CQUI_expansion2",
        "wonderbuiltpopup_CQUI",
        "BoostUnlockedPopup_BTT",
        "BoostUnlockedPopup_REU",
        "real_fixes_ChooseArtifact",
        "DL_TechCivicCompletedPopup",
        "HD_DedicationPopup",
    }) do
        assert(acSrc:find(modScript, 1, true), "AutoClose missing VFS chain for " .. modScript)
    end
end

-- 4. CivvisHotseatView.lua: Harmony in Diversity & CQUI map layer chains
do
    local hvSrc = readFile("tools/civ6_control/mod/CivvisHotseatView.lua")
    for _, modScript in ipairs({
        "DL_WorldViewIconsManager",
        "WorldViewIconsManager_CQUI",
        "unitflagmanager_CQUI",
        "MapPinManager_CQUI",
    }) do
        assert(hvSrc:find(modScript, 1, true), "CivvisHotseatView missing VFS chain for " .. modScript)
    end
end

-- 5. CivvisSoloMark.lua: RestartButton/HelperButton save+restore, Empire_Details/Tourist_Tokens, MoreLenses, TradeRoutes
do
    local smSrc = readFile("tools/civ6_control/mod/CivvisSoloMark.lua")
    assert(smSrc:find("Empire_Details", 1, true) and smSrc:find("Tourist_Tokens", 1, true), "LENS_LAYERS must guard Empire_Details and Tourist_Tokens")
    assert(smSrc:find("MinimapPanel_GetActiveModLens", 1, true), "CivvisSoloMark must probe More Lenses active mod lens")
    assert(smSrc:find("TradeRoutes", 1, true), "CivvisSoloMark must clear orphaned Better Trade Screen TradeRoutes hexes")
    assert(smSrc:find("view.buttons", 1, true), "CivvisSoloMark must save and restore guardMenu disabled button states")
end

-- 6. CivvisHotseatCover.lua: multi-human dealNote() isolation
do
    local hcSrc = readFile("tools/civ6_control/mod/CivvisHotseatCover.lua")
    assert(hcSrc:find("noteSeenBySeat", 1, true) and hcSrc:find("noteTarget", 1, true),
        "CivvisHotseatCover must track per-seat dealNote cursors for multi-human hotseat")
end

print("r4_solo_ui_compat_test: all assertions passed")
