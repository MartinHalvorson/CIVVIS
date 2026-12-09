-- `stranded-scientist-passes-the-claim`: the bridge passes on the exact Great
-- Person it names, only while that person is the current offer and the claim
-- is due, through the shipped REJECT_GREAT_PERSON operation.
local here = arg[0]:match('(.*)/[^/]*$') or '.'
local function stub() return setmetatable({}, {__index=function() return stub() end,__call=function() return stub() end,__newindex=function() end}) end
setmetatable(_G,{__index=function() return stub() end})
CivvisControlConfig={};Automation={Log=function() end};
local LEAKEY,SALAM=41,42
local canRecruit,canReject,claimant=true,true,nil
local timeline={{Individual=LEAKEY},{Individual=SALAM}}
local gp={GetTimeline=function() timeline[1].Claimant=claimant;return timeline end,
 CanRecruitPerson=function(_,pid,ind) assert(pid==0 and ind==LEAKEY);return canRecruit end,
 CanRejectPerson=function(_,pid,ind) assert(pid==0 and ind==LEAKEY);return canReject end}
GameInfo=setmetatable({GreatPersonIndividuals={[LEAKEY]={GreatPersonIndividualType='GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY',GreatPersonClassType='GREAT_PERSON_CLASS_SCIENTIST'},
 [SALAM]={GreatPersonIndividualType='GREAT_PERSON_INDIVIDUAL_ABDUS_SALAM',GreatPersonClassType='GREAT_PERSON_CLASS_SCIENTIST'}},UnitOperations={},UnitCommands={}},
 {__index=function() return stub() end})
Game={GetLocalPlayer=function() return 0 end,GetCurrentGameTurn=function() return 144 end,GetGreatPeople=function() return gp end}
PlayerOperations={PARAM_GREAT_PERSON_INDIVIDUAL_TYPE='individual',REJECT_GREAT_PERSON=77}
local requests,got=0,nil
UI={RequestPlayerOperation=function(pid,op,p) assert(pid==0 and op==77);requests=requests+1;got=p end}
assert(loadfile(here..'/CivvisControlAgent.lua'))()
local player={}
local row={kind='gp_pass',verb='GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY'}
local function reject(expected)
 local n=requests;local ok,why=CivvisApplyOrder(player,0,row,144);assert(not ok and why==expected,tostring(why));assert(requests==n)
end
-- The claim is due: pass on Leakey with her timeline id.
local ok,why=CivvisApplyOrder(player,0,row,144)
assert(ok and why=='GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY' and requests==1,tostring(why))
assert(got.individual==LEAKEY)
-- Points short of the claim: no early reject cost.
canRecruit=false;reject('gp_pass_not_due');canRecruit=true
-- The host will not let us pass (already passed).
canReject=false;reject('gp_cannot_pass');canReject=true
-- 080107Z t134: the turn our points meet her cost the host RESERVES her for
-- us (Claimant set, CanRecruitPerson still true). That is the one turn a
-- pass can go, and the old `Claimant == nil` test refused it.
claimant=0
local before=requests
ok,why=CivvisApplyOrder(player,0,row,144)
assert(ok and why=='GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY' and requests==before+1,tostring(why))
assert(got.individual==LEAKEY)
-- A rival holds her and we cannot recruit her: not ours to pass.
claimant=1;canRecruit=false;reject('gp_pass_not_offered');claimant=nil;canRecruit=true
-- The row names someone not on offer.
row.verb='GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD';reject('gp_pass_not_offered')
row.verb=nil;reject('gp_pass_no_individual')
print('gp_pass_test: passed')
