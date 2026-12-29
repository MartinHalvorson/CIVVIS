"""Compare two builds' final proposed host commands on the same event prefixes."""
from pathlib import Path
from pairs import LAB
from collections import Counter
import json,sys
control,test=map(lambda x:LAB/x,sys.argv[1:3])
def read(p):return json.loads(p.read_text())
def minus(x,y):return [list(k) for k in (Counter(map(tuple,x))-Counter(map(tuple,y))).elements()]
def frames(d):return sorted(f.name for f in d.glob('*.json') if 'receipt' not in f.name)
names=frames(control);assert names==frames(test)
keys=lambda c:(c['tag'],c['turn'],c['city'],c['guard']['id'])
expected={keys(c) for c in read(LAB/'guard-shortlist.json')}
actual=[keys(c) for name in names for c in read(control/name)['cases']]
assert set(actual)==expected and len(actual)==29
assert len(names)==28
print(len(expected),'garrison turns,',len(actual),'garrison observations')
arms=set();deltas=[];posts=[];bad=[]
for name in names:
 a,b=read(control/name),read(test/name)
 for key in ('sha','frame','genome','cases'):
  if a[key]!=b[key]:raise ValueError((name,key))
 arms.add((a['exe'],b['exe']))
 if a['orders']!=b['orders']:
  deltas.append(dict(name=name,old=minus(a['orders'],b['orders']),new=minus(b['orders'],a['orders'])))
 for c in a['cases']:
  uid=str(c['guard']['id'])
  def orders(v):return [x[1:] for x in v['orders'] if x[0]=='unit' and x[2]==uid]
  old,new=orders(a),orders(b);gao=uid=='1900550' and '012213Z-70-' in name
  if gao or old!=new:
   posts.append(dict(name=name,city=c['name'],health=c['hp'],wall=c['wall'],unit=uid,old=old,new=new))
   print(name,c['name'],old,'->',new)
  if gao and any(x[0]=='MOVE_TO' for x in new):bad.append(name)
assert len(arms)==1 and len([p for p in posts if p['unit']=='1900550'])==2
print(len(names),'states',len(deltas),'changed')
(LAB/'guard-compare.json').write_text(json.dumps(dict(hashes=next(iter(arms)),n=len(names),diffs=deltas,posts=posts),indent=1)+'\n')
assert not bad,bad
