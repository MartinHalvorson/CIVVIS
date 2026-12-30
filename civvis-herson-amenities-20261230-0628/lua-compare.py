"""Fixture for the shipped selector only, modeling unpriced/copy preference by menu order. No vendor answers supplied."""
import json,subprocess,sys
from pathlib import Path
p=Path('tradbase/tools/civ6_control/mod')
t=(p/'deal_luxury_quote_test.lua').read_text().split('local function open()')[0]
t=t.replace('if owner == 3 then','if owner ~= 7 then').replace('return owned[forType] end','return owned[forType] or 0 end')
t+="""
local function run(rows)
 reset()
 local choices = {}
 for _,item in ipairs(rows) do
  local tab = {}
  for k,key in ipairs(item[2]) do
   local id = tonumber(key)
   local name = "RESOURCE_"..tostring(id)
   resourceRows[name]={ ResourceType=name,Index=id,ResourceClassType="RESOURCECLASS_LUXURY" }
   table.insert(tab,{ForType=id, MaxAmount=1, IsValid=true})
  end
  local _,player = fixture({theirTable=tab})
  local sent,reason=applyOrder(player,7,{kind="buy",subject=tostring(item[1]),verb="LUXURY_ANY",x=100,y=0},TURN)
  local pending=trade.pending[item[1]]
  local which=pending and tonumber(pending.want:match("(%d+)$"))
  if not which and reason~="buy_no_luxury" then error(tostring(reason)) end
  choices[#choices+1]=tostring(which or 0)
 end
 realPrint(table.concat(choices,","))
end
"""
test=Path('selection.lua')
test.write_text(t+'dofile(arg[1])(run)\n')
for label in sys.argv[1:]:
 a=json.load(open(label+'-paired.json'))
 lookup={name:i+100 for i,name in enumerate(sorted({x for d in a for p in d['old'] for x in d['menu'][p]}))}
 out=[];counts=[0,0]
 for d in a:
  for arm in ['old','new']:
   items=[]
   for p_id in d[arm]:
    menu=sorted(d['menu'][p_id],key=lambda x:x!=d['observed'][p_id])
    items.append('{'+p_id+',{'+','.join(str(lookup[x]) for x in menu)+'}}')
   out.append('run({'+','.join(items)+'})')
 data=Path(label+'-cases.lua');data.write_text('return function(run)\n'+'\n'.join(out)+'\nend\n')
 log=Path(label+'-selection.txt')
 with log.open('w') as f:subprocess.run(['lua5.1','-e','arg={[0]="'+str(p)+'/test.lua",[1]="'+str(data)+'"}; dofile("selection.lua")'],check=True,stdout=f)
 lines=log.read_text().splitlines()
 assert len(lines)==len(out)
 for i,d in enumerate(a):
  for arm in range(2):
   r=list(map(int,lines[2*i+arm].split(',')));nz=[x for x in r if x]
   assert len(nz)==len(set(nz))
   if arm==0:assert r==[lookup.get(d['observed'][p],0) for p in d['old']],(d['tag'],d['t'],r)
   assert len(nz)==d['bounds'][arm]==d['bounds'][-1 if arm else 0]
   counts[arm]+=len(nz)
 print(label,len(a),'rounds',counts,'gains',counts[1]-counts[0])
