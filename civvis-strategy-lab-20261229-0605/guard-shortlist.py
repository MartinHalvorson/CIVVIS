"""At-war cities still loyal. Compare first and last frame at the same turn. A drop in defense can have multiple causes."""
from pathlib import Path
import json,os,glob,collections as C
l=Path(os.environ['LAB'])
rows=[r for p in (l/'garrisons-v2').glob('*.json') for r in json.load(p.open()) if r['reported'] and r['reported'].get('at_war_when_held') and r['loyalty']>25]
cases={}
for r in rows:
 for a,b in zip(r['frames'][::2],r['frames'][1::2]):
  assert a['t']==b['t'] and a['phase']==0 and b['phase']==1
  if a['frame']==b['frame'] or not any(u['d']<=2 for u in a['them']):continue
  u,v=a['guard'],b['guard']
  if not u or u['hp']<70 or b['defense']>a['defense']-4:continue
  if v and (v['id']==u['id'] or v['combat']>=u['combat']-5):continue
  later=next((x for x in b['ours'] if x['id']==u['id']),None)
  before=next((x for x in a['ours'] if v and x['id']==v['id']),None)
  prior='none' if not v else ('new' if not before else 'stack' if not before['d'] else 'adj' if before['d']==1 else 'far')
  case=dict(tag=r['tag'],lane=r['lane'],name=r['name'],pos=r['pos'],f=a['frame'],city=a['city'],turn=a['t'],until=r['next']-a['t'],guard=u,next=v,after=later,before=before,approach=prior,defense=[a['defense'],b['defense']],damage=a['damage'],hostiles=[x['kind'] for x in a['them'] if x['d']<=2])
  cases[r['tag'],a['t'],a['city']]=case
(l/'guard-shortlist.json').write_text(json.dumps(list(cases.values()),indent=1))
print('Included',len(cases),'cities',len(set((r['tag'],r['city']) for r in cases.values())),C.Counter(x['approach'] for x in cases.values()))
for c in list(cases.values())[:15]:
 def unit(u):return u['kind'][5:] if u else '-'
 print(c['tag'][-14:-1],c['turn'],c['name'],c['until'],c['damage'],c['defense'],unit(c['guard']),unit(c['next']), c['approach'],c['after'] and c['after']['d'])
