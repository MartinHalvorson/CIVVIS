import json,statistics as st,collections as C,csv
from pathlib import Path
from rhai_war_fit import hexdist as dist
active=json.load(open("active.json"))
rows=[];mil=[];games=[];w=[]
for f in sorted(Path('series').glob("*.json")):
 d=json.loads(f.read_text());tag=d['tag'];width=d['width'];treat=active[tag]['g']
 s={int(t):x for t,x in d["states"].items()}; units=C.defaultdict(list);warriors=C.defaultdict(list);hits=d['verified']
 for t,x in s.items():
  for k,v in x['s'].items():units[k].append((t,v[:2]))
  for k,v in x['w'].items():warriors[k].append((t,v[:2],v[2]))
 def nearest(t,p):return min((dist(p,c,width)for c in s[t]['cities']),default=999)
 for k,qs in warriors.items():
  for a,b,c,e in zip(qs,qs[1:],qs[2:],qs[3:]):
   if a[0]>40 or a[0]+3!=e[0] or a[1]!=c[1]or b[1]!=e[1]or a[1]==b[1]:continue
   w.append((tag,a[0],nearest(a[0],a[1]),a[2],e[2],s[a[0]]['mil']))
 for k,qs in units.items():
  t,pos=qs[0];end,last=qs[-1];hit=hits.get(k)
  if not s[t]['cities'] or t>80: continue
  gap=any(a[0]+1!=b[0]for a,b in zip(qs,qs[1:]))
  placed=[]
  if hit in s and hit+1 in s:placed=[c for c in s[hit+1]['cities']if c not in s[hit]['cities']]
  distance=nearest(hit,placed[0])if len(placed)==1 else None
  stall=sum(1 for a,b in zip(qs,qs[1:])if a[1]==b[1])
  back=sum(1 for a,b,c in zip(qs,qs[1:],qs[2:])if a[1]==c[1] and a[1]!=b[1])
  rows.append(dict(tag=tag,lane=d['lane'],close=int('settler-founds-close-to-home'in treat),sooner=int('settle-sooner'in treat),id=k,t=t,age=end-t,verified=hit,delta=hit-t if hit is not None else None,at_war=s[t]['war'],cities=len(s[t]['cities']),spacing=distance,idle=stall,back=back,gap=gap))
 games.append((tag,d['lane'],next((t for t in s if len(s[t]['cities'])>=3),999)))
with open("walks.csv",'w')as f:
 z=csv.DictWriter(f,fieldnames=rows[0].keys());z.writeheader();z.writerows(rows)
print('walks',len(rows),'winners',C.Counter((x['close'],x['sooner'])for x in rows),'gaps',sum(x['gap']for x in rows))
print('warriors ABAB',len(w),len(set(x[0]for x in w)),len(set(x[0]for x in w if x[2]>=7 and x[5]<=1)),[x[1:]for x in w if x[0].endswith('150352Z')])
for label,data in [('all',rows),('active',[x for x in rows if x['close']]),('active-t2',[x for x in rows if x['close']and x['cities']<=2]),('science',[x for x in rows if x['lane']=='science'])]:
 hits=[x for x in data if x['verified']]; clean=[x for x in hits if x['spacing'] is not None]
 print(label,len(data),len(hits),len(clean),'median',st.median([x['delta']for x in hits]),'5+',sum(x['delta']>=5 for x in hits),'back',sum(x['back']>0 for x in data),'far',sum(x['spacing']>5 for x in clean))
print('city3',[(g[0][-7:],g[-1]) for g in games if g[1]=='science'])
for x in sorted((x for x in rows if x['close']), key=lambda a:a['age'], reverse=True)[:6]:print(x['tag'][-16:],x['id'],x['t'],x['age'],x['verified'],x['idle'],x['back'],x['spacing'])
