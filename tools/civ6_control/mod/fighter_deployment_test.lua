-- The fighter's current plot can be a patrol station. Only the deployment
-- menu knows the next stations offered from its home base.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local unit, calls, menu = {}, 0, {plots={0, 2, 51}}
local env = {
    CivvisK = {}, OP = {UNITOPERATION_DEPLOY=91},
    UnitOperationResults = {PLOTS="plots"},
    UnitManager = {GetOperationTargets=function(who, op)
        calls = calls + 1
        assert(who==unit and op==91)
        if menu=="fault" then error("no operation menu") end
        return menu
    end},
    Map = {GetGridSize=function() return 13,4 end},
}
setmetatable(env,{__index=getfenv()})
-- The packaged controller can put several ends on the same line.
local function loadHelper(name)
    local first = assert(source:find("function CivvisK." .. name .. "(", 1, true))
    local last = first
    repeat
        last = assert(source:find("end",last+1,true))
        local read = loadstring(source:sub(first,last+2))
        if read then setfenv(read,env); read(); return end
    until false
end
loadHelper("patrolPlots")
local plots, fighter = env.CivvisK.patrolPlots, "PROMOTION_CLASS_AIR_FIGHTER"
for _, class in ipairs({"PROMOTION_CLASS_AIR_BOMBER","PROMOTION_CLASS_MELEE",""}) do
    assert(plots(unit,class,10)==nil)
end
assert(plots(unit,fighter,0)==nil and plots(unit,fighter,-1)==nil and calls==0)
assert(table.concat(plots(unit,fighter,10),",")=="0,2,51" and calls==1)
menu={plots={}}
assert(#plots(unit,fighter,10)==0)
for _, bad in ipairs({"fault",false,{}, {plots="wrong"},{plots={[2]=1}},
                         {plots={0,-1}},{plots={0,52}},{plots={0,1.5}},{plots={0,"4"}}}) do
    menu=bad
    assert(plots(unit,fighter,10)==nil)
end
env.OP.UNITOPERATION_DEPLOY=nil
assert(plots(unit,fighter,10)==nil)
print("fighter deployment menu passed")

-- The flag reports the patrol station while its district retains the slot.
loadHelper("patrolBases")
local annotate = env.CivvisK.patrolBases
local function fixed(v) return function() return v end end
local function plane(id,owner,x,y)
    return {GetID=fixed(id),GetOwner=fixed(owner),GetX=fixed(x),GetY=fixed(y)}
end
local function base(x,y,...)
    local wing={...}
    return {GetAirSlots=fixed(1),GetX=fixed(x),GetY=fixed(y),
        GetAirUnits=function() return #wing>0,wing end}
end
local pilot=plane(10879028,1,43,21)
local home=base(37,22,pilot)
local districts,reads={home},0
local player={GetDistricts=function()
    reads=reads+1
    return {Members=function() return ipairs(districts) end}
end}
env.Map.GetPlotIndex=function(x,y) return y*60+x end
local function observed(moves,state)
    return {id=10879028,class=fighter,x=43,y=21,moves=moves,activity=state}
end
local function mark(...)
    local units={...}
    annotate(player,1,units)
    return units[1].patrol_base
end
local bomber=observed(0,"intercept")
bomber.class="PROMOTION_CLASS_AIR_BOMBER"
assert(not mark(bomber,observed(10,"intercept"),observed(-1,"intercept"),observed(0,"awake")))
assert(reads==0)
assert(mark(observed(0,"intercept"))==1357 and reads==1)
local other=observed(0,"intercept")
other.id=76
districts={home,base(0,0,plane(76,1,43,21))}
assert(mark(observed(0,"intercept"),other)==1357 and other.patrol_base==0 and reads==2)
for _,list in ipairs({
    {}, {base(1,2)}, {base(1,2,plane(10879028,2,43,21))},
    {base(1,2,plane(10879028,1,44,21))}, {base(1,2,plane(8,1,43,21))},
    {home,base(1,2,pilot)}, {home,{}}
}) do
    districts=list
    assert(not mark(observed(0,"intercept")))
end
assert(source:find("CivvisK.patrolBases%(%w+,%s*%w+,%s*%w+%);"))
print("fighter home district passed")
