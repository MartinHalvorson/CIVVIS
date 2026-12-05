-- Native garrisons need an actual denial, not a blanket city prohibition.
local here = arg[0]:match("(.*)/[^/]*$") or ".";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();
local first = assert(source:find("CivvisBoard.garrisonFortifyDenied = function", 1, true));
local last = assert(source:find("-- The furthest plot", first, true));
local unit = {};
local warrior = { Domain = "DOMAIN_LAND", Combat = 20 };
local archer = { Domain = "DOMAIN_LAND", RangedCombat = 25 };
local allowed, fail, calls = false, false, 0;
local env = {
    CivvisBoard = {}, OP = { UNITOPERATION_FORTIFY = 104 },
    type = type, pcall = pcall,
    UnitManager = {
        CanStartOperation = function(actor, hash, target, visible, loose)
            assert(actor == unit and hash == 104 and target == nil);
            assert(visible == false and loose == false, "use the strict dispatcher's gate");
            calls = calls + 1;
            if fail then error("host operation unavailable"); end
            return allowed;
        end,
    },
};
local chunk = assert(loadstring(source:sub(first, last-1) .. "\nreturn CivvisBoard.garrisonFortifyDenied"));
setfenv(chunk, env);
local denied = chunk();

assert(denied(unit, warrior, "awake", 3, 3, 0, false) == true);
assert(denied(unit, archer, "awake", 2, 2, 0, false) == true);
allowed = true;
assert(denied(unit, warrior, "awake", 3, 3, 0, false) == nil, "leave a legal garrison alone");
allowed = nil;
assert(denied(unit, warrior, "awake", 3, 3, 0, false) == nil, "unknown is not a denial");
fail = true;
assert(denied(unit, warrior, "awake", 3, 3, 0, false) == nil, "an API error is not a denial");

local prior = calls;
assert(denied(unit, warrior, "sentry", 3, 3, 0, false) == nil, "leave the wake path intact");
assert(denied(unit, warrior, "awake", 2, 3, 0, false) == nil, "arrived units are not quoted");
assert(denied(unit, warrior, "awake", 3, 3, 1, false) == nil, "already fortified");
assert(denied(unit, warrior, "awake", 3, 3, 0, true) == nil, "embarked");
assert(denied(unit, warrior, "awake", 3, 3, 0, nil) == nil, "missing embarkation state");
assert(denied(unit, { Domain = "DOMAIN_LAND" }, "awake", 3, 3, 0, false) == nil, "civilian");
assert(denied(unit, { Domain = "DOMAIN_AIR", Combat = 80 }, "awake", 3, 3, 0, false) == nil, "aircraft");
assert(calls == prior, "only ready land soldiers should incur a native quote");
