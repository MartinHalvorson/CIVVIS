-- Test the installed observer with the Firaxis report and growth interfaces.
local root = assert(arg[0]:match("^(.*[/\\])"))
local file = assert(io.open(root .. "cpl_conduct.lua", "r"))
local conduct = assert((loadstring or load)(file:read("*a") .. "\nreturn CplConduct"))()
file:close()
local messages, callback, turn = {}, nil, 1
local function constant(value) return function() return value end end
local writes, hooks = 0, {}
local function record(batch)
    writes = writes + 1
    for line in batch:gmatch("[^\n]+") do messages[line] = true end
end
Game = {GetCurrentGameTurn=function() return turn end}
Events = {TurnBegin={Add=function(read) callback=read end}}
for _, name in ipairs({"CityTransfered", "CityRemovedFromMap", "CityLiberated", "InfluenceChanged", "InfluenceGiven",
                       "GovernorAssigned", "GovernorChanged", "GovernorEjected"}) do
    Events[name]={Add=function(f) hooks[name]=f end}
end
local city = {
    GetX=constant(12), GetY=constant(19), GetOriginalOwner=constant(8), GetOwner=constant(8),
    GetGrowth=constant({GetHousing=constant(7), GetHousingFromWater=constant(6)})
}
city.GetName = constant("LOC_CITY_NAME_GENEVA")
city.GetID = constant(14)
CityManager = {GetCity=constant(city)}
local gov = {GetAssignedCity=constant(city), IsEstablished=constant(true)}
local info = {Hash=19,Name="LOC_GOVERNOR_THE_AMBASSADOR_NAME"}
GameInfo={Governors={[1]=info, GOVERNOR_THE_AMBASSADOR=info}}
Game.GetReligion = constant({GetReligions=constant({{Religion=1, Founder=0}}), HasBeenFounded=constant(true)})
GameInfo.Religions = {[1]={ReligionType="RELIGION_BUDDHISM", Pantheon=false}}
IconManager={FindIconAtlas=function(_, name, size)
    assert(name=="ICON_RELIGION_BUDDHISM" and size==22)
    return 22,0,"Art"
end}
local player = {
    GetReligion=constant({CanCreatePantheon=constant(true)}),
    IsAlive=constant(true),GetGovernors=constant({GetGovernor=constant(gov)}),
    GetID=constant(0), GetTeam=constant(0),
    GetCities=constant({GetCapitalCity=constant(city)}),
    GetTreasury=constant({GetGoldYield=constant(4), GetTotalMaintenance=constant(5)})
}
local other = {
    GetTeam=constant(1), IsAlive=constant(true), GetID=constant(1),
    GetTreasury=constant({GetGoldYield=constant(1), GetTotalMaintenance=constant(1)})
}
PlayerManager = {GetAliveMajors=constant({player, other})}
local chief = 0
Players = {[0]=player, [1]=other,
    [8]={IsAlive=constant(true),GetInfluence=constant({GetTokensReceived=constant(3),GetSuzerain=function() return chief end})}}
PlayerConfigurations = {[1]={GetCivilizationTypeName=constant("CIVILIZATION_MAYA")}, [0]={GetCivilizationTypeName=constant("CIVILIZATION_MAYA")}, [8]={GetCivilizationTypeName=constant("CIVILIZATION_GENEVA")}}
Cities = {GetCityInPlot=function(x, y) assert(x==12 and y==19) return city end}
DealItemTypes = {GOLD=7}
DealItemSubTypes = {NONE=-1}
local payer = 1
local payment = {GetEnactedTurn=constant(2), GetDuration=constant(2), GetAmount=constant(3)}
local deal = {FindItemsByType=function(_, kind, sub, source)
    assert(kind==7 and sub==-1)
    if source==payer then return {payment} end
end}
DealManager = {GetPlayerDeals=function(a, b) assert(a==0 and b==1) return {deal} end}
conduct.watch({[8]=city}, 2, record)
callback()
assert(messages["CIVVISCPL religion_icons=1"])
turn=2
callback()
assert(messages["CPLHOLD 2 CIVILIZATION_GENEVA=8"] and messages["CPLFUNDS 2 2 2"])
assert(messages["CPLHOME 2 0 12,19 6 7"] and messages["CPLNET 2 0 incoming"])
assert(messages["CIVVISCPL payments=v1"] and messages["CPLPAY 2 -1,0 1:0:3:2:2"])
assert(writes==3 and messages["CPLWATCH 2 3 0"])
assert(messages["CPLFAITH 2 yx 0=RELIGION_BUDDHISM@22:0:617274"])
assert(messages["CPLLEAD 2 4 CIVILIZATION_GENEVA=CIVILIZATION_MAYA:0"])
chief=-1
hooks.GovernorAssigned(8,14,0,1)
assert(messages["CPLGOV 2 assigned CIVILIZATION_MAYA:0 LOC_GOVERNOR_THE_AMBASSADOR_NAME 8 14 LOC_CITY_NAME_GENEVA"])
assert(messages["CPLCOURT 2 2 0 CIVILIZATION_MAYA:0=8:14:1:3,CIVILIZATION_MAYA:1=unknown"])
assert(messages["CPLSHIFT 2 CIVILIZATION_GENEVA CIVILIZATION_MAYA:0 none"])
hooks.CityRemovedFromMap(0, 41)
assert(messages["CPLCITY 2 removed 0 41 CIVILIZATION_GENEVA=8"])
hooks.CityRemovedFromMap(8, 42)
hooks.CityTransfered(0, 45)
hooks.CityLiberated(8, 48)
assert(messages["CPLCITY 2 removed 8 42"] and messages["CPLCITY 2 transfer 0 45"])
assert(messages["CPLCITY 2 liberated 8 48"])
turn=3
city.GetOwner=constant(0)
payer=0
callback()
assert(messages["CPLWATCH 3 3 4"])
assert(messages["CPLHOLD 3 CIVILIZATION_GENEVA=0"])
assert(not messages["CPLNET 3 0 outgoing"])
Players[1].GetTeam=constant(0)
callback()
assert(messages["CPLNET 3 0 outgoing"] and messages["CPLPAY 3 -1,0 0:1:3:2:2"])
-- One negative account can have obligations in both directions.
deal.FindItemsByType = constant({payment})
callback()
assert(messages["CPLPAY 3 -1,0 0:1:3:2:2,1:0:3:2:2"] and messages["CPLNET 3 0 incoming"])
turn=4
Cities.GetCityInPlot=constant(nil)
callback()
assert(messages["CPLHOLD 4 CIVILIZATION_GENEVA=empty"] and messages["CPLPAY 4 -1,0 -"])
assert(not messages["CPLNET 4 0 outgoing"] and not messages["CPLHOME 4 0 12,19 6 7"])
turn=5
Cities.GetCityInPlot=constant(city)
city.GetOriginalOwner=constant(9)
payment.GetDuration=constant(0)
callback()
assert(messages["CPLHOLD 5 CIVILIZATION_GENEVA=replaced"] and not messages["CPLNET 5 0 outgoing"])
PlayerManager.GetAliveMajors=constant({player})
callback()
assert(messages["CPLPAY 5 -1,x -"] and messages["CPLFUNDS 5 1 1"])
turn=6
PlayerManager.GetAliveMajors=constant({player, other})
player.GetTreasury=nil
city.GetOriginalOwner=nil
callback()
assert(messages["CPLHOLD 6 CIVILIZATION_GENEVA=unknown"] and messages["CPLPAY 6 unknown"])
assert(messages["CPLFUNDS 6 0 2"])


-- When ownership has changed, the observer cannot certify all the minors.
city.GetOriginalOwner = constant(8)
city.GetOwner = constant(1)
Cities.GetCityInPlot = constant(city)
hooks.CityRemovedFromMap(0, 55)
assert(messages["CPLCITY " .. turn .. " removed 0 55"])
print("CPL conduct observer passed")
