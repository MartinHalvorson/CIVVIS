-- A command line reload can change which database rules Civ VI starts with.
-- Run the installed agent's startup path before the first order.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local agent = assert(loadfile(here .. "/CivvisControlAgent.lua"))
local handle = {}
setmetatable(handle, {
    __index = function() return handle end,
    __call = function() return handle end,
    __newindex = function() end,
})
local function up(fn, name, set)
    for i = 1, 100 do
        local k, v = debug.getupvalue(fn, i)
        if k == nil then break end
        if k == name then
            if set ~= nil then
                collectgarbage("collect")
                debug.setupvalue(fn, i, set)
            end
            return v
        end
    end
    error("missing upvalue " .. name)
end
local function check(saved, requested, expected, changes)
    local cfg = { CheckSavedController = true, Survey = false, Rehost = false,
        StartAfterTicks = 2, HotseatAgentCheatLevels = { ["0"] = requested } }
    for key, value in pairs(changes or {}) do cfg[key] = value end
    local reads, seats, limit, last = 0, {}, false
    local env = {
        CivvisControlConfig = cfg,
        Game = { GetCurrentGameTurn = function() return 78 end, GetLocalPlayer = function() return 0 end },
        GameConfiguration = {
            SetMaxTurns = function() limit = true end,
            GetValue = function() end,
        },
        PlayerManager = { GetAliveMajorIDs = function() return { 0, 1 } end },
        GameInfo = setmetatable({}, { __index = function()
            return setmetatable({}, { __call = function() return function() end end })
        end }),
        Players = { [0] = { GetProperty = function(_, key)
            reads = reads + 1
            if saved == false then error("receipt read failed") end
            local value = saved[key:gsub("^CivvisHandicap", "")]
            if value ~= nil then return value end -- a missing property returns no results
        end } },
    }
    env._G = env
    setmetatable(env, { __index = function(_, k)
        if _G[k] ~= nil then return _G[k] end
        return handle
    end })
    setfenv(agent, env)()
    local start = up(env.CivvisQueue.onUnitSettled, "ensureStarted")
    up(start, "emit", function(kind, body)
        last = kind
        if kind == "seat" then seats[#seats+1] = body end
    end)
    cfg.MaxTurns = 250
    start()
    assert(not limit and not env.CivvisK.savedControllerChecked)
    start()
    start()
    if expected then
        assert(up(start, "finished") and not limit and not env.CivvisK.savedControllerChecked)
        assert(#seats == 1 and seats[1].saved_bonus_error:find(expected, 1, true), expected)
        assert(last == "saved_bonus_error_flush")
    else
        assert(not up(start, "finished") and limit and #seats == 0)
        if cfg.CheckSavedController and not cfg.Hotseat then
            assert(env.CivvisK.savedControllerChecked)
        else
            assert(reads == 0)
        end
    end
end
check({}, nil)
check({}, -3, "without --civvis-difficulty")
check({}, 0, "without --civvis-difficulty")
check({ Difficulty = 1 }, nil, "--civvis-difficulty 1")
check({ Level = 0 }, nil, "--civvis-difficulty 4")
check({ Difficulty = 8, Level = 4 }, nil, "--civvis-difficulty 8")
check({ Level = 5 }, nil, "--cheat-level 5")
check({ Level = 6 }, 6)
check({ Difficulty = 1 }, -3)
check({ Difficulty = 8, Level = 4 }, -3) -- gameplay keeps and reports the saved level
check({ Level = 0 }, 0)
check({ Level = 4 }, 4)
check({ Level = 1, Difficulty = 8 }, 4, "inconsistent")
check({ Level = 7 }, 1, "inconsistent")
check({ Difficulty = 0 }, 0, "inconsistent")
check({ Partial = { uncertain = "modifier" } }, 4, "unfinished")
check(false, 0, "Could not read")
check(false, 4, nil, { Hotseat = true, SoloSeat = true })
check(false, 4, nil, { CheckSavedController = false })
print("saved_controller_bonus_test: ok")
