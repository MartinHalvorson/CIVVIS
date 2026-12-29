"""Show actual final changes, including replans, without attributing a win to them."""
from pairs import LAB
from pathlib import Path
from collections import Counter,defaultdict
from repairs_native import xy,dis
import gzip,json,sys
def read(p):return json.loads(p.read_text())
r=LAB/'history-replay'/sys.argv[1];cases=read(r/'comparison.json')['diffs'];by=defaultdict(dict);rows=[]
for x in cases:by[x['tag']][x['frame_index']]=x
for tag,c in by.items():
 a,b=[read(r/(tag+'-'+str(i)+'.json'))for i in (0,1)]
 assert a['inputs']['forces']==b['inputs']['forces'] and a['inputs']['sha256']==b['inputs']['sha256']
 old,new=[g['game']['decisions']for g in (a,b)]
 f=LAB/'history-replay'/(a['game']['lane']+'--'+tag+'.gz')
 n=-1
 with gzip.open(f)as stream:
  for line in stream:
   if b'"kind": "state"'not in line and b'"kind":"state"'not in line:continue
   n+=1
   if n not in c:continue
   s=json.loads(line);x=c[n];t,frame=x['turn'],x['frame']
   assert old[n][:2]==new[n][:2]==[s['turn'],s['frame']]==[t,frame]
   ids=sorted({int(v[2])for v in x['old']+x['new']if v[0]=='unit'})
   for uid in ids:
    u=next(z for z in s['units']if z['id']==uid);city=next((z for z in s['cities']if xy(u)==xy(z)),None)
    def move(v):return [z[1] for z in v if z[0]=='unit' and z[2]==str(uid)]
    def after(v):return [(i,move(o))for r,i,o in v if r==t and i>frame and move(o)]
    def cityinfo(c):return [c['name'],c['max_damage']-c['damage'],c['max_wall_damage']-c['wall_damage']] if c else ['-',0,0]
    row=dict(tag=tag,turn=t,frame=frame,unit=uid,kind=u['kind'],city=cityinfo(city),old=move(x['old']),new=move(x['new']),next_old=after(old),next_new=after(new));rows.append(row)
    print(tag[-10:],t,frame,*row['city'],u['kind'][5:],row['old'],'→',row['new'],'later',row['next_new'])
print('deltas',len(cases),'games',len(by),'units',len(rows),'verb counts',Counter((tuple(r['old']),tuple(r['new']))for r in rows))
(r/'affected.json').write_text(json.dumps(rows,indent=1)+'\n')
