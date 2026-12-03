-- Exercise the actual native End Turn parking pass, with positive route evidence.
local here = arg[0]:match("(.*)/[^/]*$") or ".";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();
local first = assert(source:find("local function parkReadyUnits(player,", 1, true));
local last = assert(source:find("-- --------------------------------------------------------- city production", first, true));

local function unit(id, unitType)
    return {nativeID = id, GetID = function() return id; end, GetUnitType = function() return unitType; end};
end

local onRoute, idleTrader, warrior = unit(458756, 14), unit(20, 14), unit(21, 22);
local orderCalls, routeReads, goReady, unreadable, routes = {}, 0, nil, false, {};
local routesByCity = {GetOutgoingRoutes = function()
    routeReads = routeReads + 1;
    if unreadable then error("trade component unavailable"); end
    return routes;
end};
local player = {GetUnits = function()
    return {GetFirstReadyUnit = function()
        local ready = goReady;
        goReady = nil;
        return ready;
    end};
end};
local env = {
    cfg = {CivvisDecides = true},
    GameInfo = {Units = {UNIT_TRADER = {Index = 14}}},
    try = function(fn, fallback) local ok, value = pcall(fn); if ok then return value; end; return fallback; end,
    eachCity = function(p, fn)
        assert(p == player);
        fn({GetTrade = function() return routesByCity; end});
    end,
    eachUnit = function(p, fn)
        assert(p == player);
        fn(onRoute); fn(idleTrader); fn(warrior);
    end,
    orderIdle = function(u)
        local id = u.nativeID;
        orderCalls[id] = (orderCalls[id] or 0) + 1;
        if u == onRoute then return nil; end
        return "UNITOPERATION_SKIP_TURN";
    end,
    ipairs = ipairs, type = type, tonumber = tonumber, pcall = pcall,
};
local chunk = assert(loadstring(source:sub(first, last-1) .. "\nreturn parkReadyUnits"));
setfenv(chunk, env);
local park = chunk();

routes = {{TraderUnitID = 458756}, {TraderUnitID = -1}, {TraderUnitID = 21}};
assert(park(player) == 2, "the idle trader and the non-trader are still parked");
assert(orderCalls[458756] == nil and orderCalls[20] == 1 and orderCalls[21] == 1,
    "the roster pass should skip only the known active trader");
assert(routeReads == 1, "both traders share one read of their city's outgoing routes");

orderCalls = {}; goReady = onRoute;
assert(park(player) == 2 and orderCalls[458756] == 2,
    "a host-ready unit still receives both original passes even if the route lookup disagrees");

orderCalls = {}; unreadable = true;
assert(park(player) == 2 and orderCalls[458756] == 1, "unreadable route state cannot suppress recovery");
unreadable = false; routes = {}; orderCalls = {};
assert(park(player) == 2 and orderCalls[458756] == 1, "a route that finished is immediately eligible again");

routes = {{TraderUnitID = 458756}}; orderCalls = {};
local readId = onRoute.GetID;
onRoute.GetID = function() return nil; end;
assert(park(player) == 2 and orderCalls[458756] == 1, "unknown identity cannot suppress recovery");
onRoute.GetID = readId;

routes = {{TraderUnitID = 458756}}; orderCalls = {}; routeReads = 0;
env.cfg.CivvisDecides = false;
assert(park(player) == 2 and orderCalls[458756] == 1 and routeReads == 0,
    "no added native reads or changed operations on the legacy controller");
print("active trade route only spares the verified trader from roster-wide parking");
