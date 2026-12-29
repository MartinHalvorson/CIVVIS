from pairs import LAB,digest,summary
import json,collections as C,sys
from pathlib import Path
tag='science-denial-trains-spies'
def read(p):return json.loads(p.read_text())
def analyze(n):
 m=read(LAB/n/'manifest.json');d=read(LAB/(n+'.paired.json'))
 c=d['by_tag'][tag]; assert c['added']==[tag]and not c['removed']
 def games(p):
  assert d['hashes'][Path(p).name]==digest(p)
  return {r['seed']:r for r in map(json.loads,open(p))if r['kind']=='game'}
 rows=[]
 for b in m.get('confirm_runs',[m]):
  a=games(b['baseline_jsonl']);f=games(next(q['jsonl'] for q in b['arms'] if q['tag']==tag));assert a.keys()==f.keys()
  for k,x in a.items():
   y=f[k];assert x['player_target']==y['player_target'] and x['game']==y['game']
   def trace(g):return {r['turn']:r for r in g['trace']}
   s,t=trace(x),trace(y);first=next((p for p in sorted(s.keys()|t.keys())if s.get(p)!=t.get(p)),None)
   def space(g):return {z:g.get('project_turns',{}).get(z)for z in ['launch_earth_satellite','exoplanet_expedition']}
   rows.append(dict(seed=k,first=first,lane=x['player_target'],wins=[x['win'],y['win']],victory=[x['victory'],y['victory']],project=[space(x),space(y)]))
 print(n,len(rows),'changed',c['changed'],'trace diffs by turn',[(t,sum((r['first'] or 1000)<=t for r in rows)) for t in [70,100,120,150,250]])
 print('wins',c['base_wins'],c['arm_wins'],'losses',[dict(C.Counter(r['victory'][i]for r in rows if not r['wins'][i]))for i in (0,1)])
 print('space',[[sum(bool(r['project'][i][x]) for r in rows)for i in (0,1)]for x in ['launch_earth_satellite','exoplanet_expedition']])
 (LAB/(n+'.spies.json')).write_text(json.dumps(rows,indent=1)+'\n')
for x in sys.argv[1:]:analyze(x)
