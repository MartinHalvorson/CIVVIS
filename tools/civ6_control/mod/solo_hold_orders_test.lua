
-- A Single Player rival's units are put on hold once, not on every update until its
-- turn is over: the repeats filled the game's queue faster than it emptied.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local host = {}
setmetatable(host, {
    __index = function() return host end, __call = function() return host end,
    __newindex = function() end,
})
setmetatable(_G, { __index = function() return host end })
local activated, sent, now = nil, {}, 100
Events = setmetatable({ PlayerTurnActivated = { Add = function(f) activated = f end } },
    { __index = function() return host end })
ExposedMembers = { CivvisSoloOpen = { seat = 3, person = 0 } }
CivvisControlConfig = { HotseatSeat = 3, SoloSeat = true }
GameInfo = { UnitOperations = {} }
local OP = {}
for i, name in ipairs({ "SKIP_TURN", "FORTIFY", "ALERT", "MOVE_TO" }) do -- no SLEEP row
    OP[name] = 1000 + i
    GameInfo.UnitOperations["UNITOPERATION_" .. name] = { Hash = 1000 + i }
end
PlayerManager = { GetAliveMajorIDs = function() return { 0, 3 } end }
UI = { GetElapsedTime = function() return now end }
local shipped = {
    RequestOperation = function(...) sent[#sent + 1] = { select("#", ...), ... } end,
    RequestCommand = function(...) sent[#sent + 1] = { select("#", ...), ... } end,
    CanStartOperation = function() return "asked" end,
}
UnitManager = shipped
assert(loadfile(here .. "/CivvisSoloSeat.lua"))()
assert(UnitManager ~= shipped and UnitManager.CanStartOperation() == "asked")
local function unit(id) return { GetID = function() return id end } end
local a, b = unit(1), unit(2)
local function went(u, op, ...)
    local before = #sent
    UnitManager.RequestOperation(u, OP[op], ...)
    return #sent == before + 1
end
activated(3)
assert(went(a, "SKIP_TURN") and went(b, "SKIP_TURN"))
assert(sent[1][1] == 2 and sent[1][2] == a and sent[1][3] == OP.SKIP_TURN, "exactly the two arguments")
assert(not went(a, "SKIP_TURN") and not went(b, "SKIP_TURN"))
assert(went(a, "FORTIFY") and not went(a, "FORTIFY"), "another kind of hold is an order of its own")
-- 60 updates a second for 46 seconds: 5 orders for each kind, not 2,760.
local count = 0
for i = 1, 46 * 60 do
    now = 100 + i / 60
    if went(b, "SKIP_TURN") then count = count + 1 end
end
assert(count == 4, count) -- after 2, 6, 14 and 30 s
-- Another order in between, and the unit can be put on hold at once.
now = 200
assert(went(a, "ALERT") and not went(a, "ALERT"))
assert(went(a, "MOVE_TO", { 5, 6 }) and sent[#sent][1] == 3 and went(a, "MOVE_TO", { 5, 6 }), "moves are never held back")
assert(went(a, "ALERT") and not went(a, "ALERT"))
UnitManager.RequestCommand(a, 77)
assert(sent[#sent][1] == 2 and sent[#sent][3] == 77 and went(a, "ALERT"))
UnitManager.RequestCommand(a, 78, "x")
assert(sent[#sent][1] == 3 and went(a, "ALERT") and not went(a, "ALERT"))
-- The next turn begins afresh, and so does a clock that starts over.
activated(3)
assert(went(a, "ALERT") and not went(a, "ALERT"))
now = 1
assert(went(a, "ALERT") and not went(a, "ALERT"))
-- With no clock and with no id every order goes out as before.
UI.GetElapsedTime = nil
CivvisSolo.shipped.UI = {}
assert(went(a, "ALERT") and went(a, "ALERT") and went({}, "SKIP_TURN") and went({}, "SKIP_TURN"))
io.write("solo_hold_orders_test: ok\n")
