-- The fighter's current plot can be a patrol station. Only the deployment
-- menu knows the next stations offered from its home base.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local first = assert(source:find("function CivvisK.patrolPlots(", 1, true))
local last = assert(source:find("\nend\n", first, true))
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
local read = assert(loadstring(source:sub(first,last+3)))
setfenv(read,env); read()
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
