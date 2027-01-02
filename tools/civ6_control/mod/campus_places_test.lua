-- The order that seats a citizen in a Campus, through the shipped dispatcher.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
    return setmetatable({}, { __index = function() return stub() end,
        __call = function() return stub() end, __newindex = function() end })
end
setmetatable(_G, { __index = function() return stub() end })
Automation = { Log = function() end }
Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 90 end }
CityCommandTypes = { MANAGE = 30, PARAM_MANAGE_CITIZEN = "manage", PARAM_X = "x", PARAM_Y = "y" }
CityCommandResults = { PLOTS = "plots", CITIZENS = "citizens", MAX_CITIZENS = "most",
    LOCKED_CITIZENS = "locked" }
GameInfo = setmetatable({ Districts = { [4] = { DistrictType = "DISTRICT_CAMPUS" },
    [7] = { DistrictType = "DISTRICT_THEATER" } } }, { __index = function() return stub() end })
local mode, fail = nil, nil
UI = { GetInterfaceModeParameter = function(key)
    assert(key == "manage")
    return mode
end }
local owner, district = 0, 4
local city = { GetOwner = function() return 0 end, GetID = function() return 9 end }
local player = { GetCities = function() return { FindID = function(_, id)
    return id == 9 and city or nil
end } end }
local plot = { GetIndex = function() return 67 end, GetOwner = function() return owner end,
    GetDistrictType = function() return district end }
Map = { GetPlot = function(x, y) if x == 11 and y == 7 then return plot end end }
local seated, places, placed = { 1, 1 }, { 1, 3 }, { 0, 1 }
local clicks, allowed = 0, true
CityManager = {
    GetCommandTargets = function(actor, command, params)
        -- Without the parameter Civilization VI takes no citizen order at all.
        assert(actor == city and command == 30 and params.manage == (mode or true))
        assert(params.x == nil and params.y == nil)
        if fail == "targets" then error("no targets") end
        if fail == "absent" then return nil end
        return { plots = { 12, 67 }, citizens = seated, most = places, locked = placed }
    end,
    CanStartCommand = function(actor, command, params)
        assert(actor == city and command == 30 and params.x == 11 and params.y == 7)
        return allowed
    end,
    RequestCommand = function(actor, command, params)
        assert(actor == city and command == 30 and params.manage == (mode or true))
        assert(params.x == 11 and params.y == 7)
        if fail == "request" then error("host refused") end
        clicks = clicks + 1
    end,
}
assert(pcall(assert(loadfile(here .. "/CivvisControlAgent.lua"))))
local apply = assert(rawget(_G, "CivvisApplyOrder"))
local function seat(subject, verb)
    return apply(player, 0, { kind = "seat_citizen", subject = subject or "9",
        verb = verb or "DISTRICT_CAMPUS", x = "11", y = "7" }, 90)
end
local function refused(reason, subject, verb)
    local sent, why = seat(subject, verb)
    assert(not sent and why == reason, tostring(why))
end

-- One click a call, inside the city screen and outside it.
local sent, why = seat()
assert(sent and why == "citizen_seat_requested" and clicks == 1, tostring(why))
mode = 5
assert(seat() and clicks == 2)
mode = nil

-- A click on a full district would send its citizens away.
seated[2] = 3; refused("district_full"); seated[2] = 1
placed[2] = 3; refused("district_full"); placed[2] = 1

-- The plan may be a frame old.
refused("no_city", "8")
refused("district_changed", "9", "DISTRICT_SEOWON")
district = 7; refused("district_changed"); district = -1; refused("district_changed"); district = 4
owner = 1; refused("plot_owner_changed"); owner = 0
allowed = false; refused("cannot_seat_citizen"); allowed = true
fail = "absent"; refused("citizen_seat_not_offered")
fail = "targets"; refused("citizen_targets_unavailable")
fail = "request"; refused("citizen_request_unavailable")
fail = nil
assert(clicks == 2)
print("campus places: ok")
