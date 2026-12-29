from trades_exact import *
import hashlib
root=lab/'slot-frozen-probe'
changes=[];total=0;direct=set()
for p in sorted(root.glob('[0-9]*.json')):
 rec=json.loads(p.read_text());s=rec['summary'];total+=1
 assert rec['arms'][0]['genome']==rec['arms'][1]['genome']
 if s['targeted']:direct.add(p.name)
 if not s['old'] and not s['new']:continue
 assert len(s['old'])==len(s['new'])==1 and s['old'][0][:3]==s['new'][0][:3] and s['old'][0][1]=='TRADE_ROUTE'
 uid=int(s['old'][0][2]);r=next(i for i in rec['inputs'] if i['unit']==uid and i.get('kind') in ['placed','over'])
 f=lab/'slot-boards'/s['tag']/'events.jsonl'
 if not f.exists():f=lab/'replay'/s['tag']/'events.jsonl'
 with f.open('rb') as fh:b=fh.read(s['bytes'])
 assert hashlib.sha256(b).hexdigest()==s['sha256']
 v=json.loads(b.splitlines()[-1]);assert v['turn']==s['turn'] and v['frame']==s['frame']
 trader=next(u for u in v['units'] if u['id']==uid and u['kind']=='UNIT_TRADER' and u['moves']>0)
 assert coords(trader)==tuple(r['origin'])
 city=next(c for c in v['cities'] if coords(c)==coords(trader))
 cids={coords(c) for c in v['cities']}
 options=[q for q in v['route_options'] if origin(q)==coords(trader)]
 assert options
 def pick(k):
  to=tuple(map(int,s[k][0][-2:]));q=next(q for q in options if dest(q)==to)
  y=q['yields'];left=city['growth_threshold']-city['food'];rate=city['food_surplus']+y['food']
  return dict(dest=to,domestic=to in cids,yields={k:v for k,v in y.items() if v},growth=math.ceil(left/rate) if rate>0 else None)
 old,new=pick('old'),pick('new')
 changes.append(dict(index=p.stem,tag=s['tag'],lane=s['lane'],turn=s['turn'],frame=s['frame'],unit=uid,origin=r['origin'],name=city['name'],pop=r['pop'],capacity=r['cap'],built=r['built'],foundations=r['foundations'],kind=r['kind'],old=old,new=new))
 print(p.stem,city['name'],r['kind'],old['yields'],old['growth'],new['yields'],new['growth'])
assert total==108 and len(changes)==5
(root/'choices.json').write_text(json.dumps(changes,indent=1)+'\n')
print(total,'boards',len(direct),'direct',len(changes),'different')
