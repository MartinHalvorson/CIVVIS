-- On a Single Player rival's first activated turn the first board can go to
-- the engine immediately. Its first decision must already have the settings.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local host = {}
setmetatable(host, {
    __index = function() return host end, __call = function() return host end,
    __newindex = function() end,
})
setmetatable(_G, { __index = function() return host end })
local activated
Events = setmetatable({
    PlayerTurnActivated = { Add = function(f) activated = f end },
}, { __index = function() return host end })
ExposedMembers = {}
CivvisControlConfig = { Hotseat = true, HotseatSeat = 3, SoloSeat = true, Survey = true }
GameConfiguration = {
    GetValue = function() return nil end,
    GetRuleSet = function() return "RULESET_EXPANSION_1" end,
}
Game = {
    GetLocalPlayer = function() return 0 end,
    GetCurrentGameTurn = function() return 1 end,
    GetMaxGameTurns = function() return 250 end,
}
PlayerManager = { GetAliveMajorIDs = function() return {0, 3} end }
GameInfo = setmetatable({}, { __index = function()
    return setmetatable({}, { __call = function() return function() return nil end end })
end })
local seen, seat = {}
local function find(fn, key, replace)
    for i = 1, 100 do
        local name, value = debug.getupvalue(fn, i)
        if not name then break end
        if name == key then
            if replace then
                -- Lua 5.1 needs a full collection before replacing shared upvalues.
                collectgarbage("collect")
                debug.setupvalue(fn, i, replace)
            end
            return value
        end
    end
    error("no upvalue "..key)
end
print = function() end
assert(loadfile(here .. "/CivvisSoloSeat.lua"))()
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local start = find(CivvisQueue.onUnitSettled, "ensureStarted")
find(start, "emit", function(kind, fields)
    if kind == "seat" then seat = fields end
    if kind == "seat" or kind == "hotseat_seat" then seen[#seen + 1] = kind end
end)
-- The turn handler calls tick here, which can publish the board on the
-- first call. The stub marks that boundary without running a whole game.
find(CivvisQueue.onPeekPulse, "tick", function() seen[#seen + 1] = "tick" end)
activated(3)
assert(#seen == 0, "no reservation")
ExposedMembers.CivvisSoloOpen = {seat = 3, person = 0}
activated(2)
assert(#seen == 0, "another rival")
activated(3)
assert(table.concat(seen, ",") == "seat,hotseat_seat,tick", "first activation: " .. table.concat(seen, ","))
assert(seat.local_player == 3 and seat.computer and seat.ruleset == "RULESET_EXPANSION_1")
start()
start()
assert(#seen == 3, "one startup")
io.write("ok  the seat is published before the first board\n")
