"""For each affected pair, find the first changed observable board. Describe the origin, affected bonus and later growth where direct."""
from pairs import LAB,digest
from pathlib import Path
import collections as C,json,math,sys
def read(p):return json.loads(p.read_text())
labels=['slot-whole','slot-science','slot-verify']
def go(label,proof):
 s=proof['seed']; leaves=LAB/'measured-boards'/label
 def rows(mode):
  leaf=leaves/(str(s)+'-'+mode)
  if not (leaf/'result.json').exists():return
  stamp=read(leaf/'result.json'); assert stamp['seat']==proof['seat'] and stamp['reproduced']
  path=leaf/f"{s}-{proof['seat']}.jsonl";assert digest(path)==stamp['board']
  assert stamp['journal']==digest(next((LAB/label).glob(mode+f"*.jsonl.journal.{s}.txt")))
  return {a['turn']:a for a in map(json.loads,path.open())}
 a,b=rows('base'),rows('test')
 if not a or not b:return
 common=sorted(set(a)&set(b));first=next((t for t in common if a[t]!=b[t]),None)
 q=dict(label=label,seed=s,win=proof['win'],when=first,trace=[],cause=None)
 def scan(t):
  eligible=[]
  for cid,xy,name,pop,food,count,found in a[t]['slots']:
   city=next(z for z in a[t]['cities']if z['cid']==cid)
   cap=city['capacity'];old=count>=cap;new=count+found==cap
   if old==new or pop not in [3,6,9]:continue
   q0=dict(id=cid,name=name,pop=pop,count=count,found=found,cap=cap,added=new,remaining=round(city['food_cost']-city['food'],2),rate=round(city['turn_food']-2*pop,2),headroom=city['headroom'],amenity=city['amenities'],loyalty=city['loyalty'])
   eligible.append(q0)
  return eligible
 if first is None:q['cause']='journal-only';return q
 t=first-1;assert a[t]==b[t];q['trace']=scan(t);q['board_diff']=sorted(k for k in a[first]if a[first][k]!=b[first][k])
 f=next((t for t in common if a[t]['active']!=b[t]['active']),None);q['route']=f
 if f is None:q['cause']='no-route-difference';return q
 old,new=([r for r in x[f]['active'] if r not in y[f]['active']]for x,y in [(a,b),(b,a)]);q.update(old=old,new=new)
 if f!=first:q['cause']='another-observation-first';return q
 if not len(old)==len(new)==1 or old[0][0]!=new[0][0]:q['cause']='other-origin';return q
 cid=old[0][0];city=next((z for z in q['trace']if z['id']==cid),None)
 if not city:q['cause']='other-decision';return q
 q['cause']='counts-foundation' if city['added'] else 'already-full'
 q['origin']=city
 def attainment(board):
  nxt=opened=None
  for u in range(first,first+10):
   if u not in board:break
   row=next((z for z in board[u]['slots'] if z[0]==cid),None)
   if not row:break
   if row[3]>city['pop'] and nxt is None:nxt=u-t
   if row[5]+row[6]>city['count']+city['found']and opened is None:opened=u-t
  return dict(pop=nxt,extra=opened,observed=u-t if u in board and row else u-t-1)
 q['later']=[attainment(g)for g in [a,b]]
 q['food_rate']=[next((round(c['turn_food']-2*c['pop'],2)for c in g[first]['cities']if c['cid']==cid),None) for g in [a,b]]
 return q
res=[];keys=0
for label in labels:
 proof=LAB/label/'proof.json';assert digest(proof)==read(LAB/label/'results.json')['proof_hash']
 for p in read(proof):
  if p['journals_equal']and not p['changes']:continue
  keys+=1;x=go(label,p)
  if not x:continue
  res.append(x)
  print(p['seed'],''.join(str(int(z))for z in p['win']),x['when'],x['cause'],x.get('origin',{}).get('name',''),x.get('food_rate'),[(z['pop'],z['extra'])for z in x.get('later',[])])
print(len(res),'of',keys,C.Counter(x['cause']for x in res))
if '--final'in sys.argv:
 assert len(res)==keys
 (LAB/'slot-examples.json').write_text(json.dumps(res,indent=1)+'\n')
