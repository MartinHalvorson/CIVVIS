-- Check what reaches the embedded channel, including the encoded packet.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
    return setmetatable({}, {
        __index = function() return stub() end,
        __call = function() return stub() end,
        __newindex = function() end,
    })
end
local config = { Play = false, RunTag = "embedded-p1", HotseatSeat = 1, SoloSeat = true, SoloEmbedded = true }
CivvisControlConfig = config
local enabled
GameConfiguration = { GetValue = function(key)
    if key == "CIVVIS_LAST_SEEN" then return enabled end
end }
local views = { [1]={}, [2]={} }
local function observer(id)
    return {
        IsVisible = function(_, x, y) return views[id][x] == true end,
        IsRevealed = function(_, x, y) return views[id][x] ~= nil end,
    }
end
PlayersVisibility = { [1]=observer(1), [2]=observer(2) }
local result, raw, closing
Automation = { Log = function() error("private board sent to a log") end }
CivvisSolo = { channel = { emit = function(kind, row, encoded)
    if kind=="state" and closing then return end
    result, raw = row, encoded
    return kind=="state"
end } }
setmetatable(_G, {__index=function() return stub() end})
local function load(option)
    enabled = option
    assert(loadfile(here .. "/CivvisControlAgent.lua"))()
    -- Exercise the same local function that accepts host movement callbacks.
    for i=1,100 do
        local name, call = debug.getupvalue(CivvisLedger.onUnitMoved, i)
        if name == "emit" then return call end
    end
    error("cannot find the controller's emitter")
end
local function tile(visible, farm)
    return {x=3,y=6,t="TERRAIN_GRASS",vis=visible,im=farm,yl={3,1},o=4,unknown="private"}
end
local function board(size)
    return {public_stats={city_count=2,population=8,suzerain_count=1},
        rivals={{player=4,public_stats={city_count=3,population=size+9,wonder_count=2,suzerain_count=3},cities={{id=11,x=3,y=6,pop=size,defenses={hp=10}}}}},
        minors={{player=5,suzerain=4,cities={{id=12,x=9,y=2,pop=size}}}},
        cities={{id=7,pop=8}}}
end
-- Only explicit false / zero turns last-seen fog memory off; by default
-- (nil, 1, true, and non-SoloSeat controllers alike) fogged plots and cities
-- freeze to their last active sighting.
for _, value in ipairs({{false}, {0}, {"0"}, {"false"}}) do
    local emit = load(value[1])
    local original = board(12)
    emit("state", original)
    assert(result == original and result.rivals[1].cities[1].pop == 12)
    assert(result.rivals[1].public_stats.suzerain_count==3)
    assert(result.rivals[1].public_stats.city_count==3 and result.rivals[1].public_stats.population==21)
end
for _, option in ipairs({{}, {1}, {true}, {"1"}, {"true"}}) do
    CivvisSeat.seat=1
    local emit = load(option[1])
    views[1] = {[3]=false,[9]=false}
    views[2] = {[3]=false,[9]=false}
    local first = {plots={tile(false,"SECRET")}}
    emit("tiles", first)
    local cold = result.plots[1]
    assert(cold.t=="TERRAIN_GRASS" and cold.im==nil and not cold.yl and not cold.unknown, "cold geography only")
    assert(not raw:find("SECRET",1,true) and first.plots[1].im=="SECRET")
    local initial = board(13)
    emit("state", initial)
    local stats = result.rivals[1].public_stats
    assert(not stats.city_count and not stats.population, "foreign totals include unseen cities")
    assert(not stats.suzerain_count and not raw:find('"suzerain_count":3',1,true), "includes unmet city-states")
    assert(result.minors[1].suzerain==4 and result.public_stats.suzerain_count==1)
    assert(initial.rivals[1].public_stats.suzerain_count==3)
    assert(stats.wonder_count==2 and result.public_stats.population==8 and result.public_stats.city_count==2)
    assert(not raw:find('"population":22',1,true) and not raw:find('"city_count":3',1,true))
    assert(initial.rivals[1].public_stats.population==22, "preserve the source stats")
    assert(#result.rivals[1].cities==0 and #result.minors[1].cities==0 and result.cities[1].pop==8)
    assert(initial.rivals[1].cities[1].pop==13, "caller keeps its own state")
    views[1][3],views[1][9]=true,true
    local seen = {plots={tile(true,"KNOWN")}}
    emit("tiles", seen)
    assert(result.plots[1].im=="KNOWN")
    seen.plots[1].yl[1]=50
    local previous=board(4)
    previous.rivals[1].cities[1].faiths={{pressure=267}}
    emit("state", previous)
    assert(not result.rivals[1].public_stats.population, "one visible city does not reveal the rest")
    assert(result.rivals[1].cities[1].pop==4 and result.minors[1].cities[1].pop==4)
    -- A late callback can prepare a board that the channel declines
    -- after handoff. It must neither replace nor erase delivered records.
    local accepted = result
    local late = board(18)
    late.rivals[1].cities[1].faiths={{pressure=283}}
    late.minors[1].cities={}
    closing=true
    emit("state", late)
    assert(result==accepted)
    closing=false
    previous.rivals[1].cities[1].defenses.hp=0
    views[1][3],views[1][9]=false,false
    emit("tiles", {plots={tile(false,"SECRET")}})
    assert(not raw:find("SECRET",1,true) and raw:find("KNOWN",1,true))
    assert(not result.plots[1].vis and result.plots[1].yl[1]==3)
    result.plots[1].yl[1]=90
    emit("tiles", {plots={tile(false,"MORE")}})
    assert(result.plots[1].yl[1]==3)
    local gone=board(37)
    gone.minors[1].cities={}
    emit("state", gone)
    assert(result.rivals[1].cities[1].faiths[1].pressure==267, "discarded board changed pressure")
    assert(not raw:find('"pressure":283',1,true))
    assert(not raw:find('"pop":37',1,true) and result.rivals[1].cities[1].defenses.hp==10)
    assert(result.minors[1].cities[1].pop==4, "a razed town stays until seen")
    -- A different seat looking at the same coordinates starts cold.
    CivvisSeat.seat=2
    emit("tiles", {plots={tile(false,"SECRET")}})
    assert(not result.plots[1].im)
    emit("state",gone)
    assert(#result.rivals[1].cities==0)
    CivvisSeat.seat=1
    views[1][3],views[1][9]=true,true
    emit("state",gone)
    assert(result.rivals[1].cities[1].pop==37 and #result.minors[1].cities==0)
    -- A missing sight API must never expose a hidden replacement.
    PlayersVisibility[1]=nil
    emit("state",board(57))
    assert(not raw:find('"pop":57',1,true))
    PlayersVisibility[1]=observer(1)
    -- Non-SoloSeat controllers (live SP / Hot Seat) enforce last-seen memory too.
    config.SoloSeat=false
    Automation.Log = function() end
    views[1][3],views[1][9]=true,true
    emit("state",gone)
    views[1][3],views[1][9]=false,false
    local ordinary=board(99)
    emit("state",ordinary)
    assert(not raw:find('"pop":99',1,true) and result.rivals[1].cities[1].pop==37)
    assert(not result.rivals[1].public_stats.population and not result.rivals[1].public_stats.city_count)
    Automation.Log = function() error("private board sent to a log") end
    config.SoloSeat=true
    -- A city once seen keeps the faith its banner shows under fog. Its size and
    -- its walls stay as last seen.
    local function following(size, faith, pressure)
        local b=board(size)
        local c=b.rivals[1].cities[1]
        c.religion_observed,c.religion,c.faiths=true,faith,{{religion=faith,followers=size,pressure=pressure}}
        return b
    end
    views[1][3],views[1][9]=true,true
    emit("state",following(6,"RELIGION_ISLAM",100))
    views[1][3],views[1][9]=false,false
    emit("state",following(8,"RELIGION_BUDDHISM",300))
    local town=result.rivals[1].cities[1]
    assert(town.religion=="RELIGION_BUDDHISM" and town.faiths[1].pressure==300, "a banner in fog shows today's faith")
    assert(town.pop==6)
    -- The Religion screen counts a rival's cities for everybody who has met it.
    -- One seat's count is never another's, and cities the seat knows all count.
    CivvisReligionState.listedCities={[1]={[4]=3},[2]={[4]=5}}
    emit("state",board(8))
    assert(result.rivals[1].public_stats.listed_cities==3 and not result.rivals[1].public_stats.population)
    assert(not result.rivals[1].public_stats.city_count, "the full total stays home")
    CivvisReligionState.listedCities={[1]={[4]=0}}
    emit("state",board(8))
    assert(result.rivals[1].public_stats.listed_cities==1)
    CivvisReligionState.listedCities={}
end
-- What the Religion screen lists: a founded religion's followers, no Pantheon.
local function town(...)
    local rows={...}
    return {GetReligion=function() return {GetReligionsInCity=function() return rows end} end}
end
assert(CivvisReligionState.listed(town({Religion=0},{Religion=3,Followers=1})))
assert(not CivvisReligionState.listed(town({Religion=0,Followers=4},{Religion=-1,Followers=2})))
assert(not CivvisReligionState.listed({}))
assert(CivvisReligionState.listed({}, {{religion="RELIGION_PANTHEON"},{religion="RELIGION_ISLAM"}}))
assert(not CivvisReligionState.listed(nil, {{religion="RELIGION_PANTHEON"},{followers=3}}))
print("rival last sightings passed")
