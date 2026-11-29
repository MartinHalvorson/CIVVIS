-- `palace-makes-room-for-the-music`: the Palace's work moves to an empty
-- Amphitheater or Art Museum slot, so a waiting Great Musician can use it.
local here = arg[0]:match('(.*)/[^/]*$') or '.'
local function stub() return setmetatable({}, {__index=function() return stub() end,__call=function() return stub() end,__newindex=function() end}) end
setmetatable(_G,{__index=function() return stub() end})
CivvisControlConfig={};Automation={Log=function() end};
local PALACE,AMPHI,MUSEUM=1,5,7
-- slots[city][building][slot] = great work index
local slots={[10]={[PALACE]={[0]=1}},[20]={[AMPHI]={[0]=2},[MUSEUM]={}}}
local made={[1]=5,[2]=5}
local has={[10]={[PALACE]=true},[20]={[AMPHI]=true,[MUSEUM]=true}}
local count={[PALACE]=1,[AMPHI]=2,[MUSEUM]=3}
local pillaged,fail=false,false
local works={[1]={GreatWorkType='W1',GreatWorkObjectType='GREATWORKOBJECT_WRITING'},[2]={GreatWorkType='W2',GreatWorkObjectType='GREATWORKOBJECT_WRITING'}}
local function city(id)
 local b={HasBuilding=function(_,bi) return has[id][bi]==true end,IsPillaged=function() return pillaged end,
  GetNumGreatWorkSlots=function(_,bi) return count[bi] end,
  GetGreatWorkInSlot=function(_,bi,slot) return (slots[id][bi] or {})[slot] or -1 end,
  GetGreatWorkTypeFromIndex=function(_,i) return i end,GetTurnFromIndex=function(_,i) return made[i] end}
 return {GetID=function() return id end,GetX=function() return id end,GetY=function() return 0 end,GetBuildings=function() return b end}
end
local cities={city(10),city(20)}
local player={GetCities=function() return {Members=function() local i=0;return function() i=i+1;if cities[i] then return i,cities[i] end end end} end}
GameInfo=setmetatable({Buildings={BUILDING_PALACE={Index=PALACE},BUILDING_AMPHITHEATER={Index=AMPHI},BUILDING_MUSEUM_ART={Index=MUSEUM}},GreatWorks=works,UnitOperations={},UnitCommands={}}, {__index=function() return stub() end})
GlobalParameters={GREATWORK_ART_LOCK_TIME=10}
Game={GetLocalPlayer=function() return 0 end,GetCurrentGameTurn=function() return 20 end}
PlayerOperations={PARAM_PLAYER_ONE='player',PARAM_CITY_SRC='src',PARAM_CITY_DEST='dst',PARAM_BUILDING_SRC='bs',PARAM_BUILDING_DEST='bd',PARAM_GREAT_WORK_INDEX='work',PARAM_SLOT='slot',MOVE_GREAT_WORK=88}
local requests,got=0,nil
UI={RequestPlayerOperation=function(pid,op,p) assert(pid==0 and op==88);requests=requests+1;got=p;return not fail end}
assert(loadfile(here..'/CivvisControlAgent.lua'))()
local row={kind='palace_rehang',subject=10,verb='W1',x=20,y=1}
local function reject(expected)
 local n=requests;local ok,why=CivvisApplyOrder(player,0,row,20);assert(not ok and why==expected,tostring(why));assert(requests==n)
end
-- A Writing leaves the Palace for the Amphitheater's empty second slot.
local ok,why=CivvisApplyOrder(player,0,row,20);assert(ok and requests==1,tostring(why))
assert(got.src==10 and got.dst==20 and got.bs==PALACE and got.bd==AMPHI and got.work==1 and got.slot==1)
reject('museum_swap_turn_used');CivvisMuseumSwaps.lastTurn=-1
-- The destination slot was filled since the bridge read it.
row.y=0;reject('palace_rehang_destination_changed');row.y=1
row.y=2;reject('palace_rehang_destination_changed');row.y=1
pillaged=true;reject('palace_rehang_destination_changed');pillaged=false
-- The work is gone from the Palace, or it is a Music work (it stays).
row.verb='STALE';reject('palace_rehang_work_changed');row.verb='W1'
works[1].GreatWorkObjectType='GREATWORKOBJECT_MUSIC';reject('palace_rehang_work_changed')
-- Art goes to the Art Museum, after its ten-turn lock.
works[1].GreatWorkObjectType='GREATWORKOBJECT_LANDSCAPE';made[1]=15;row.y=0
reject('palace_rehang_art_locked');made[1]=10
ok,why=CivvisApplyOrder(player,0,row,20);assert(ok and got.bd==MUSEUM and got.slot==0,tostring(why));CivvisMuseumSwaps.lastTurn=-1
works[1].GreatWorkObjectType='GREATWORKOBJECT_WRITING';row.y=1
has[10][PALACE]=false;reject('palace_rehang_no_palace');has[10][PALACE]=true
row.x=99;reject('palace_rehang_not_ours');row.x=20
fail=true;ok,why=CivvisApplyOrder(player,0,row,20);assert(not ok and why=='palace_rehang_refused' and CivvisMuseumSwaps.lastTurn==-1)
print('palace_rehang_test: passed')
