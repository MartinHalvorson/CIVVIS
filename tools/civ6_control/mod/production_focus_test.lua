-- Native Production must round-trip independently of Food. Command numbers
-- are mocked, but both the selector and submit/acknowledgement are production code.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local section = assert(source:match("(CivvisCitizenGrowth =.-)\n%-%- Expansion2/UI/Additions/SettlerInfluenceIconManager"))
local owner, hash, production, surplus = 0, 73, 4, 6
local cityProduction
local preference, disfavor, requests = {[0]=false,[1]=false}, {[0]=false,[1]=false}, {}
local can, throws = true, false
local city = {
    GetOwner=function() return owner end,
    GetID=function() return 65536 end,
    GetProduction=function() return production end,
    GetPopulation=function() return 3 end,
    GetYield=function(_, kind) assert(kind == 1); return cityProduction or production end,
    GetGrowth=function() return {
        GetHousing=function() return 6 end, GetFoodSurplus=function() return surplus end
    } end,
    GetBuildQueue=function() return {
        GetCurrentProductionTypeHash=function() return hash end,
        GetProductionYield=function() return production end,
    } end,
    GetCitizens=function() return {
        IsFavoredYield=function(_, kind) return preference[kind] end,
        IsDisfavoredYield=function(_, kind) return disfavor[kind] end
    } end,
}
local env = setmetatable({
    YieldTypes={FOOD=0,PRODUCTION=1},
    CityCommandTypes={SET_FOCUS=12,PARAM_FLAGS=1,PARAM_YIELD_TYPE=2,PARAM_DATA0=3},
    GameInfo={Units={
        [0]={UnitType="UNIT_SETTLER"},[73]={UnitType="UNIT_SETTLER"},
        [-798712536]={UnitType="UNIT_SETTLER"},
    }},
    try=function(fn, fallback) local ok, result=pcall(fn); if ok then return result end; return fallback end,
    CivvisK={attempt=function(fn) return (pcall(fn)) end},
    CityManager={
        CanStartCommand=function(who, cmd, params)
            assert(who == city and cmd == 12 and params[1] == 0 and params[2] == 1)
            return can
        end,
        RequestCommand=function(who, cmd, params)
            assert(who == city and cmd == 12 and params[1] == 0 and params[2] == 1)
            if throws then error("request threw") end
            requests[#requests+1]=params[3]
        end,
    },
}, {__index=_G})
local chunk=assert(loadstring(section)); setfenv(chunk,env); chunk()
local focus=env.CivvisProductionFocus
assert(focus.read(city,11).favored == false and focus.read(city,11).managed == false)
preference[1]=true
assert(not focus.request(city,true,11,5) and not focus.request(city,false,11,5) and #requests == 0)
preference[1]=false; disfavor[1]=true
assert(not focus.request(city,true,11,5))
disfavor[1]=false; preference[0]=true
assert(not focus.request(city,true,11,5))
preference[0]=false; hash=0
assert(not focus.request(city,true,11,5) and #requests == 0, "stale Settler order never reshuffles citizens")
hash=-798712536; surplus=3
assert(not focus.request(city,true,11,5))
-- T9 Cartagena de Indias (20261201T125818Z, turn 56 frame 1):
-- Snapshot production is 5, even though the city yield is 5.40234.
surplus=13; production=6; cityProduction=5
assert(not focus.request(city,true,11,5), "stale queue yield above 5 must still be refused")
production=nil
assert(not focus.request(city,true,11,5), "missing queue yield must not fall back to the city yield")
production=5; cityProduction=5.40234; can=false
assert(not focus.request(city,true,11,5))
can=true; throws=true
assert(not focus.request(city,true,11,5) and #requests == 0)
throws=false
assert(focus.request(city,true,11,5) and requests[1] == 1 and #requests == 1,
    "Cartagena is eligible on the same queue yield the planner saw")
assert(not focus.read(city,11).managed, "request alone does not own the native setting")
assert(not focus.request(city,true,11,5.5) and #requests == 1)
preference[1]=true
assert(focus.read(city,11).managed and focus.request(city,true,11,6) and #requests == 1)
assert(not focus.settleEndTurn(11,7), "a fed Settler keeps its preference")

-- The central end-turn guard gives a needed release time to settle.
surplus=-1
assert(focus.settleEndTurn(11,8) and requests[2] == 0)
assert(focus.settleEndTurn(11,8.5) and #requests == 2, "no duplicate release while settling")
assert(not focus.settleEndTurn(11,9.01), "no indefinite end-turn stall")
assert(focus.settleEndTurn(12,12) and #requests == 3, "retry once next turn if needed")
preference[1]=false
assert(not focus.settleEndTurn(12,12.2) and not focus.read(city,12).managed)

-- Completing the build drops the preference. An external Food switch is
-- untouched, and a city handed to another player is no longer ours to release.
surplus=5
assert(focus.request(city,true,13,13))
preference[1]=true
assert(focus.read(city,13).managed)
preference[0]=true; hash=0
assert(focus.settleEndTurn(13,14) and requests[#requests] == 0 and preference[0])
preference[1]=false
assert(not focus.settleEndTurn(13,14.2))
preference[0]=false; hash=73
assert(focus.request(city,true,14,16))
preference[1]=true; assert(focus.read(city,14).managed)
local before = #requests
owner=1; hash=0
assert(not focus.settleEndTurn(14,17) and #requests == before and not focus.read(city,14).managed)

for _, field in ipairs({"production_favored","production_disfavored","production_focus_managed"}) do
    assert(source:find(field .. " = productionFocus and productionFocus.", 1, true))
end
assert(source:find('CivvisProductionFocus.request(city, verb == "FAVOR_PRODUCTION", turn, CivvisClock.now())',1,true))
assert(source:find('CivvisProductionFocus.settleEndTurn(turn, now)',1,true))
print("native Production focus request, ownership, stale queue and bounded release checks passed")
