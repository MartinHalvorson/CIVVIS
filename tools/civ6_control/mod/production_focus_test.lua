-- Native Production must round-trip independently of Food. Command numbers
-- are mocked, but both the selector and submit/acknowledgement are production code.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local section = assert(source:match("(CivvisCitizenGrowth =.-)\n%-%- Expansion2/UI/Additions/SettlerInfluenceIconManager"))
local owner, hash, production, surplus = 0, 73, 4, 6
local pop, housing = 3, 6
local turns, growth = 6, 6
local cityProduction
local preference, disfavor, requests = {[0]=false,[1]=false}, {[0]=false,[1]=false}, {}
local can, throws = true, false
local city = {
    GetOwner=function() return owner end,
    GetID=function() return 65536 end,
    GetProduction=function() return production end,
    GetPopulation=function() return pop end,
    GetYield=function(_, kind) assert(kind == 1); return cityProduction or production end,
    GetGrowth=function() return {
        GetHousing=function() return housing end, GetFoodSurplus=function() return surplus end,
        GetTurnsUntilGrowth=function() return growth end
    } end,
    GetBuildQueue=function() return {
        GetCurrentProductionTypeHash=function() return hash end,
        GetTurnsLeft=function() return turns end,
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
    }, Buildings={
        [911]={BuildingType="BUILDING_STATUE_LIBERTY"},[912]={BuildingType="BUILDING_MONUMENT"},
        [913]={BuildingType="BUILDING_WALLS"},[914]={BuildingType="BUILDING_GRANARY"},
        [915]={BuildingType="BUILDING_CASTLE"},[916]={BuildingType="BUILDING_STAR_FORT"},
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

-- `space-city-leans-on-production`: T11 civvis-t11-20261205T032806Z Lisbon
-- built its first Spaceport t136-t152 at 47-57 Production on +14-16 Food
-- with no Production preference. A launch site asks on 2 spare Food at any
-- Production, keeps the preference while it builds, and releases after.
owner=0; preference[1]=false; preference[0]=false
env.GameInfo.Districts={[401]={DistrictType="DISTRICT_SPACEPORT"},[402]={DistrictType="DISTRICT_CAMPUS"}}
env.GameInfo.Projects={[501]={ProjectType="PROJECT_LAUNCH_EARTH_SATELLITE"},
    [502]={ProjectType="PROJECT_ORBITAL_LASER"},[503]={ProjectType="PROJECT_ENHANCE_DISTRICT_CAMPUS"}}
production=50; surplus=15
for _, other in ipairs({402, 503}) do
    hash=other
    assert(not focus.request(city,true,20,20), "a Campus or a district project is no launch")
end
hash=401; surplus=1.5
assert(not focus.request(city,true,20,20), "a launch site with under 2 spare Food is not asked")
surplus=15
before=#requests
assert(focus.request(city,true,20,20) and requests[#requests] == 1 and #requests == before + 1,
    "a 50-Production Spaceport city on +15 Food takes the Production focus")
preference[1]=true; assert(focus.read(city,20).managed)
assert(not focus.settleEndTurn(20,21), "the Spaceport keeps its preference")
hash=501; assert(not focus.settleEndTurn(21,22), "so does the Earth Satellite after it")
hash=502; assert(not focus.settleEndTurn(21,22.1), "and a laser station")
hash=402; before=#requests
assert(focus.settleEndTurn(22,23) and requests[#requests] == 0 and #requests == before + 1,
    "an ordinary build releases the launch site's preference")
preference[1]=false
assert(not focus.settleEndTurn(22,23.5) and not focus.read(city,22).managed)

-- `diplo-wonder-leans-on-production`. T11 civvis-t11-20261205T032806Z:
-- Porto built the Statue of Liberty for 25 turns on +11..+15 Food with no
-- citizen preference. The ask needs the wonder at the head and 2+ spare
-- Food, and the preference lasts only while the wonder does.
owner=0; preference[0]=false; preference[1]=false; disfavor[0]=false; disfavor[1]=false
hash=911; production=12; cityProduction=nil; surplus=1
assert(not focus.request(city,true,20,20,"wonder"), "a wonder city needs Food to spare")
surplus=6; hash=912
assert(not focus.request(city,true,20,20,"wonder"), "an ordinary building is no Diplomatic wonder")
hash=911
assert(not focus.request(city,true,20,20), "the settler pump's ask still refuses a wonder city")
local asked = #requests
assert(focus.request(city,true,20,20,"wonder") and #requests == asked + 1 and requests[#requests] == 1)
preference[1]=true
assert(focus.read(city,20).managed)
assert(not focus.settleEndTurn(20,21), "the wonder at the head keeps its preference")
hash=73
assert(focus.settleEndTurn(20,22) and requests[#requests] == 0, "once the wonder leaves the head it lets go")
preference[1]=false
assert(not focus.settleEndTurn(20,22.5) and not focus.read(city,20).managed)
-- A starving wonder city lets go too.
hash=911; surplus=6
assert(focus.request(city,true,21,30,"wonder"))
preference[1]=true; assert(focus.read(city,21).managed)
surplus=-1
assert(focus.settleEndTurn(21,31) and requests[#requests] == 0, "a starving wonder city lets go")
preference[1]=false; surplus=6
assert(not focus.settleEndTurn(21,31.5))
-- The settler pump's preference stays the Settler's: a wonder after it does
-- not keep it.
hash=73; production=5
assert(focus.request(city,true,22,40))
preference[1]=true; assert(focus.read(city,22).managed)
hash=911
assert(focus.settleEndTurn(22,41) and requests[#requests] == 0, "a Settler's preference ends with the Settler")
preference[1]=false
assert(not focus.settleEndTurn(22,41.5))

-- `capped-city-leans-on-production`. T11 civvis-t11-20261205T140935Z: Rome
-- at t120 stood twelve citizens on eleven Housing on +21 Food, growth at a
-- quarter, no preference. The ask needs no Housing to spare and 4+ spare
-- Food, and the preference lasts until Housing frees two slots.
owner=0; preference[0]=false; preference[1]=false; disfavor[0]=false; disfavor[1]=false
hash=912; production=43; cityProduction=nil; pop=12; housing=13; surplus=21
assert(not focus.request(city,true,30,50,"capped"), "a city with Housing to spare is not capped")
housing=11; surplus=3
assert(not focus.request(city,true,30,50,"capped"), "a capped city needs 4 Food to spare")
surplus=21; preference[0]=true
assert(not focus.request(city,true,30,50,"capped"), "a Food preference is left alone")
preference[0]=false; housing=nil
assert(not focus.request(city,true,30,50,"capped"), "an unreadable Housing never asks")
housing=11
assert(not focus.request(city,true,30,50), "the settler pump's ask still refuses a capped Monument city")
asked = #requests
assert(focus.request(city,true,30,50,"capped") and #requests == asked + 1 and requests[#requests] == 1,
    "Rome on +21 Food at its Housing takes the Production focus")
preference[1]=true
assert(focus.read(city,30).managed)
surplus=2; hash=73
assert(not focus.settleEndTurn(30,51), "still capped, still fed: the preference stays, whatever it builds")
housing=13
assert(not focus.settleEndTurn(31,52), "one slot of room still holds it")
housing=14
assert(focus.settleEndTurn(31,53) and requests[#requests] == 0, "two slots of room let it go")
preference[1]=false
assert(not focus.settleEndTurn(31,53.5) and not focus.read(city,31).managed)
-- A starving capped city lets go too.
housing=11; surplus=8
assert(focus.request(city,true,32,60,"capped"))
preference[1]=true; assert(focus.read(city,32).managed)
surplus=-1
assert(focus.settleEndTurn(32,61) and requests[#requests] == 0, "a starving capped city lets go")
preference[1]=false; surplus=8
assert(not focus.settleEndTurn(32,61.5))

-- Kty, turn 68. The newly requested preference must really shorten the build.
pop=2; housing=3; surplus=3; hash=913; turns=6; growth=6
local function askFinish()
    return focus.request(city,true,68,70,"finish")
end
local function confirmRelease()
    assert(requests[#requests]==0)
    preference[1]=false
    assert(not focus.settleEndTurn(69,74) and not focus.read(city,69).managed)
end
for _,head in ipairs({73,913,914,915,916}) do
    hash=head
    assert(focus.finishBuild(city)==head)
end
for _,head in ipairs({0,911,912,99999}) do
    hash=head
    assert(not askFinish(),"a different or missing build should be refused")
end
hash=913; housing=4; assert(not askFinish())
housing=3; surplus=2; assert(not askFinish())
surplus=3; turns=1; assert(not askFinish())
turns=6; growth=1; assert(not askFinish())
growth=6; preference[0]=true; assert(not askFinish())
preference[0]=false; disfavor[1]=true; assert(not askFinish())
disfavor[1]=false
assert(askFinish()); preference[1]=true
assert(focus.read(city,68).managed)
assert(focus.settleEndTurn(68,71),"unchanged deadline gives the preference back")
confirmRelease()
assert(askFinish()); preference[1]=true; turns=5; surplus=2
assert(not focus.settleEndTurn(68,71),"a faster build keeps the preference")
turns=1
assert(not focus.settleEndTurn(69,72),"keep it through the last turn")
hash=914; turns=7
assert(focus.settleEndTurn(69,73),"a new Granary does not inherit the wall preference")
confirmRelease()
surplus=3; turns=6
assert(askFinish()); preference[1]=true; turns=4; surplus=0
assert(focus.settleEndTurn(68,71),"keep a Food reserve even when production rose")
confirmRelease()
surplus=3; turns=6
assert(askFinish()); preference[1]=true; turns=4; housing=4
assert(focus.settleEndTurn(68,71),"release at full growth")
confirmRelease()

for _, field in ipairs({"production_favored","production_disfavored","production_focus_managed"}) do
    assert(source:find(field .. " = productionFocus and productionFocus.", 1, true))
end
assert(source:find('CivvisProductionFocus.request(city, verb == "FAVOR_PRODUCTION", turn, CivvisClock.now())',1,true))
assert(source:find('CivvisProductionFocus.settleEndTurn(turn, now)',1,true))
assert(source:find('CivvisProductionFocus.request(city, true, turn, CivvisClock.now(), "wonder")',1,true))
assert(source:find('CivvisProductionFocus.request(city, true, turn, CivvisClock.now(), "capped")',1,true))
print("native Production focus request, ownership, stale queue, launch site, capped city and bounded release checks passed")
