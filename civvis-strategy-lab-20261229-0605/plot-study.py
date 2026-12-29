from pathlib import Path
from pairs import LAB,digest
from collections import Counter
import json,gzip,re,sys,statistics as st
def read(p):return json.loads(p.read_text())
def xy(r):return (r['x'],r['y'])
def game(row):
 tag=row['tag'];f=Path(row['file']);start=1;te=0;research=0;boosted=None;active=0;last=81
 width=row.get('width',74)
 def dist(a,b):
  x,y=a;l,m=b;dy=y-m
  return min((abs(dx)+abs(dy)+abs(dx+dy))//2 for n in (-width,0,width)for dx in [x-l-y//2+m//2+n])
 def local(c,worked):
  origin=xy(c);return [(p,u['yl'],u.get('r'),u.get('im'),dist(p,origin),u.get('f'))for p,u in have.items()if u.get('o')==0 and u.get('oc')==c['id'] and u.get('yl')and not u.get('d') and not u.get('w')and not u.get('submerged')and not u.get('flooded') and u.get('vis')and p not in worked and p!=origin and dist(p,origin)<=3]
 events=[];have={};states=[];work={};developed={};snapshots={}
 with gzip.open(f) as handle:
  for l in handle:
   z=json.loads(l);k=z['kind'];t=z.get('turn') or 0
   if t>last+12:break
   if k=='tiles':
    for p in z.get('plots',[]):have[xy(p)]=p
   elif k=='state':
    work.setdefault(t,set()).update((xy(o),c['id'])for c in z['cities']for o in c.get('worked',[]))
    developed.setdefault(t,set()).update(xy(o)for c in z['cities']for o in c.get('districts',[]) if 'x'in o)
    if t<start or t>last+1:continue

    frame=z.get('frame',0);cities=z['cities']
    positions={(c['id'],q['g'],xy(q)):have.get(xy(q)) for c in cities for q in c.get('plot_purchases',[]) if q.get('g')}
    previous=states[-1] if states else None
    if previous:
     gained=[(cid,price,pos,before,have.get(pos))for (cid,price,pos),before in previous['offers'].items()if have.get(pos,{}).get('oc')==cid and have[pos]['o']==0 and before and before.get('o')==-1]
     previous['gained']=gained;previous['after']=[t,frame,z['gold']]
    pool={xy(o)for c in cities for o in c.get('worked',[])}
    summary={c['id']:dict(name=c['name'],idle=local(c,pool),turns=c.get('growth_turns'),food=c.get('food_surplus'),pop=c['pop'],at=xy(c),loyalty=c.get('loyalty'),housing=c.get('housing'),worked=[(xy(q),q.get('yields'))for q in c.get('worked',[])],head=c.get('producing'))for c in cities}
    states.append(dict(t=t,frame=frame,gold=z['gold'],gpt=z.get('gold_per_turn'),offers=positions,city=summary,slots=z.get('trade_capacity',0),running=len(z.get('trade_routes',[])),war=any(v.get('at_war') for v in z.get('rivals',[]))))
    snapshots.setdefault(t,[]).append((frame,z['gold']))
   elif k=='order_verified'and start<=t<last:
    order=z['order_kind'];verb=z.get('verb','')
    if order in ('buy_plot','buy','purchase','buy_building','buy_unit')or'UPGRADE'in verb or'purchase'in order:events.append(dict(t=t,cid=z.get('subject'),order=order,action=verb))
 buys=[]
 for r in events:
  if r['order']!='buy_plot':continue
  cap=re.search(r'GOLD_CAP=([\d.]+)',r['action'])
  if not cap:continue
  possible=[]
  for s in states:
   if s['t']!=r['t']:continue
   for cid,price,pos,before,after in s.get('gained',[]):
    if cid!=r['cid']or price>float(cap[1]):continue
    turns=[t for t in range(s['t']+1,s['t']+11)if t in work]
    worked=[t for t in turns if any(p==pos for p,c in work[t])]
    possible.append(dict(t=s['t'],frame=s['frame'],cid=cid,price=price,at=pos,yields=before.get('yl'),resource=before.get('r'),feature=before.get('f'),stock=s['gold'],after=s['after'],match=s['after'][0]==s['t']and s['gold']-s['after'][2]==price,observed=len(turns),worked=worked,city=s['city'][cid],slots=s['slots'],running=s['running'],war=s['war'],district=any(pos in developed[t]for t in turns)))
  if len(possible)==1 and possible[0] not in buys:buys+=possible
 heads=Counter(q['head']for q in []if q['t']<last)
 q=dict(tag=tag,lane=row['lane'],t0=start,te=te,boost=boosted,research=research,active=active,events=events,matched=buys,heads=heads,stock=snapshots,paid_offer=sum(w['pay'] for w in []if w['t']<last),source=digest(f));return q

def run(row):
 directory=LAB/'plots';directory.mkdir(exist_ok=True)
 p=directory/(row['tag']+'.json')
 if not p.exists():p.write_text(json.dumps(game(row))+'\n')
 r=json.loads(p.read_text());assert digest(Path(row['file']))==r['source'];return r
if __name__=='__main__':
 src=sys.argv[1]
 rows=[dict(lane=p.stem.split('--')[0],tag=p.stem.split('--')[1],file=str(p)) for p in sorted((LAB/'history-replay').glob('*.gz'))] if src=='study' else read(LAB/('plots-'+src+'-games.json'))
 data=[run(z) for z in rows];(LAB/('plots-'+src+'.json')).write_text(json.dumps(data,indent=1)+'\n')
 print(len(data),'games',sum(len(r['matched']) for r in data),'matched')
