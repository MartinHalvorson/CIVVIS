from pathlib import Path
from pairs import LAB,digest
from collections import Counter
import json,gzip,re,sys,statistics as st
def read(p):return json.loads(p.read_text())
def xy(r):return (r['x'],r['y'])
def game(row):
 tag=row['game'];f=LAB/'history-replay'/(row['lane']+'--'+tag+'.gz');link=read(LAB/'route-slots'/(f.stem+'.json'));assert link['digest']==digest(f)
 d=read(LAB/'turns'/(tag+'.json'));start=1 if '--all80'in sys.argv else row['t0'];te=row['te'];research=next((int(t)for t,ss in d.items() if any('currency' in s['techs'] for s in ss)),None)
 boosted=next((int(t)for t,ss in d.items() if any('currency' in s['boosted_techs'] for s in ss)),None)
 active=next((int(t)for t,ss in d.items() if any('TECH_CURRENCY'==s.get('research')for s in ss)),None)
 if '--missed'in sys.argv and boosted is not None:return
 assert research and ((boosted is not None)==(te<=research))
 last=81 if '--all80' in sys.argv else min(research,te)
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
    summary={c['id']:dict(name=c['name'],pop=c['pop'],at=xy(c),loyalty=c.get('loyalty'),housing=c.get('housing'),worked=[(xy(q),q.get('yields'))for q in c.get('worked',[])],head=c.get('producing'))for c in cities}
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
  if len(possible)==1:buys+=possible
 heads=Counter(q['head']for q in row['opportunity']if q['t']<last)
 q=dict(tag=tag,lane=row['lane'],t0=start,te=te,boost=boosted,research=research,active=active,events=events,matched=buys,heads=heads,stock=snapshots,paid_offer=sum(w['pay'] for w in row['opportunity']if w['t']<last),source=digest(f));return q
data=[z for r in read(LAB/'route-delay.json')if(z:=game(r))]
(LAB/('cash-80.json' if '--all80' in sys.argv else 'cash-missed.json'if'--missed'in sys.argv else'cash-first.json')).write_text(json.dumps(data,indent=1)+'\n')
for r in data:
 if r['boost']is None and '--all80' not in sys.argv:
  print(r['tag'][-15:],r['t0'],r['research'],r['te'],r['heads'],r['paid_offer'])
  print(' purchases',Counter(e['order']for e in r['events']),'found',[(a['t'],a['price'],a['match'],len(a['worked']))for a in r['matched']])
assert all(len(set((r['t'],r['frame'],tuple(r['at'])) for r in q['matched']))==len(q['matched']) for q in data)
receipts=[r for q in data for r in q['events']if r['order']=='buy_plot'];ok=[r for q in data for r in q['matched']if r['match']and r['observed']==10]
print(len(data),'cases with',len(receipts),'plot receipts and',len(ok),'uniquely matched to exact same-turn expense and ten observations',sum(not u['worked']for u in ok),'unused',sum(u['price']for u in ok if not u['worked']),'Gold')
