"""Count opportunities for the two-Archer shortcut by valid native offer."""
from pathlib import Path
import os,json,collections as C,statistics as st,re
l=Path(os.environ['LAB']);d=json.load((l/'research-prefixes/summary.json').open());z=C.Counter();cases=[]
for p in (l/'replay').glob('*/events.jsonl'):
 target={r['t']:r for r in d if r['tag']==p.parent.name}
 for line in p.open('rb'):
  if b'"kind": "state"' not in line and b'"kind":"state"' not in line:continue
  b=json.loads(line);t=b['turn']
  if t not in target or b.get('frame')!=target[t]['frame']:continue
  r=target[t];goal=next((k for k in r['old_why'] if '/Decision' in k and 'standing Archer' in k),None)
  if not goal:continue
  n=int(re.search('upgrade (\\d+) standing',goal).group(1))
  sel=next((w for w in b['research_tree'] if w['t']=='TECH_MACHINERY'))
  k=set(b['techs']);miss=set(sel['requires'])-k
  ready=sel['can_research']
  if not ready and 'TECH_ENGINEERING' in k:
   cases.append(dict(tag=r['tag'],t=t,n=n,own_apprenticeship='TECH_APPRENTICESHIP' in k,early=not ready,miss=sorted(miss),proposed=r['old'],hostiles=r['hostiles'],country=b.get('civ')))
  z[(n,'ready' if ready else 'Engineering only' if 'TECH_ENGINEERING' in k else 'no Engineering')]+=1
print(z);print(len(cases),'cases blocked on Iron Working,',sum(a['n']==2 for a in cases),'exactly two archers.')
for x in cases:
 if x['n']==2 or not x['own_apprenticeship']:print(x['tag'],x['t'],x['n'],x['miss'],x['proposed'],x['hostiles'],x['own_apprenticeship'])
(l/'machinery-cases.json').write_text(json.dumps(cases,indent=1)+'\n')
