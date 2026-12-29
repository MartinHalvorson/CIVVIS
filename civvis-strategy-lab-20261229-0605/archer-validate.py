from pathlib import Path
from live_decisions import orders_of
import json,sys,os
l=Path(os.environ['LAB']);old=l/'archer-base';new=l/'archer-test'
def load(root):return [json.load((root/(x['tag']+'-'+str(x['t'])+'.json')).open()) for x in json.load((root/'summary.json').open())]
a=load(old);b=load(new)
print(len(a),len(b),sum(bool(x['summary'].get('control')) for x in a),'controls')
assert len(a)==len(b)==59
assert len(set(x['summary']['sha256'] for x in a))==59
changes=[];why=[]
for x,y in zip(a,b):
 u=x['summary'];v=y['summary'];tag=u['tag'];t=u['t']
 assert u['sha256']==v['sha256'] and (u['tag'],u['t'],u['frame'])==(v['tag'],v['t'],v['frame'])
 assert x['genome']==y['genome']
 if u['why']!=v['why']:
  print(tag,t,u['why'][:1],v['why'][:1]);why.append([tag,t])
 o=orders_of(x['reply']);p=orders_of(y['reply'])
 if o!=p:
  before=[r for r in o if r not in p];after=[r for r in p if r not in o]
  print(tag,t,before,after);changes.append(dict(tag=tag,t=t,before=before,after=after,sha256=u['sha256']))
  assert not u.get('control') and u['n']==2 and not u['offered'] and u['archer_goal'] and not v['archer_goal']
 assert not (v['archer_goal'] and v.get('n')==2 and not v.get('control') and not v.get('offered'))
print(len(changes),'orders and',len(why),'rationales change')
(l/'archer-compare.json').write_text(json.dumps(dict(orders=changes,why=why),indent=1))
