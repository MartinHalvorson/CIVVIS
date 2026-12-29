from pairs import LAB,digest
import sys,json
def read(p):return json.loads(p.read_text())
for label in sys.argv[1:]:
 for v in read(LAB/label/'proof.json'):
  if v['journals_equal'] and not v['changes']:continue
  seed=v['seed'];rows={}
  for m in ['base','test']:
   q=LAB/'measured-boards'/label/(str(seed)+'-'+m);r=read(q/'result.json');p=next(q.glob(str(seed)+'*.jsonl'));assert r['reproduced']and r['board']==digest(p)
   d={j['turn']:j for j in map(json.loads,p.open())}
   g=next(j for j in map(json.loads,(q/'game.jsonl').open()) if j['kind']=='game')
   rows[m]=d
   print(seed,m,[g.get(k)for k in ['civ','turn','victory','cities_lost','capital_held','units_lost','alive']])
  a,b=rows.values();first=next((t for t in sorted(a.keys()&b.keys()) if a[t]!=b[t]),None)
  if first is None:continue
  prior=a[first-1]
  for c in prior['cities']:
   if c['hp']>120 or c['walls']>25:continue
   h=next((u for u in prior['soldiers']if u[1]==c['pos']),None)
   if h is None:continue
   print('first difference',first,'prior',c['name'],c['pos'],c['hp'],c['walls'],h)
   print('visible',prior['visible_faith'])
   for m,d in rows.items():
    print(m,[(t,next((c2['hp']for c2 in d[t]['cities']if c2['name']==c['name']),None),next(((u[1],u[3]) for u in d[t]['soldiers']if u[0]==h[0]),None))for t in range(first-1,max(d)+1) if t in d])
    q=LAB/'measured-boards'/label/(str(seed)+'-'+m)
    print([s[:152]for s in next(q.glob('game.jsonl.journal.*')).read_text().splitlines()if s.startswith(f"t{first-1} p{v['seat']} ")and any(w in s.lower()for w in ['missionar','heret','chariot','condemn',c['name'].lower()])][:6])
