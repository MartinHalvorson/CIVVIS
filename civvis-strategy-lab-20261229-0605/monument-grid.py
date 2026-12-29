"""Compare the same seed and game index under all four combinations."""
from pairs import LAB,digest,compare,load_rows
from pathlib import Path
from collections import Counter
import json,sys
s='science-seat-monuments';a='adaptive-and-diplomat-monuments'
def read(f):return json.loads(Path(f).read_text())
def rows(name):
 m=read(LAB/name/'manifest.json');check=read(LAB/(name+'.paired.json'));r=check['by_tag'][s]
 assert r['removed']==[s] and not r['added'] and check['seat_bonus']==2
 assert check['build'].startswith('e70964e73e')
 out={}
 for grp in m['confirm_runs']:
  assert len(grp['arms'])==1
  seeds=range(grp['start_seed'],grp['start_seed']+grp['games'])
  for role,x in [('baseline',grp['baseline_jsonl']),(s,grp['arms'][0]['jsonl'])]:
   p=Path(x);assert digest(p)==check['hashes'][p.name]
   tags=set((LAB/name/f'genome_{role}.txt').read_text().split())
   expected=set((LAB/'monument-check/genome_baseline.txt').read_text().split())-({s}if role==s else set())-({a}if name=='monument-isolated' else set())
   assert tags==expected
   key=''.join(str(int(t in tags))for t in [s,a]);dest=out.setdefault(key,{})
   bh,gg=load_rows(p,tags,seeds)
   assert len(gg)==len(seeds) and bh['rival_chairs']==5
   for i,k in enumerate(seeds):
    assert k not in dest and gg[k]['game']==i and gg[k]['player_target']=='science'
    dest[k]={'game':gg[k]}
   for j in map(json.loads,p.open()):
    if j['kind']!='rival':continue
    tag='rival_'+str(j['seat'])
    assert tag not in dest[j['seed']]
    dest[j['seed']][tag]=j
   assert all(len(v)==6 for v in dest.values())
 return out
pairs=rows('monument-check')
if '--first' not in sys.argv:pairs.update(rows('monument-isolated'))
baseline=pairs['11'];out={}
for key,g in pairs.items():
 assert g.keys()==baseline.keys() and len(g)==600
 delta=Counter();wrong=0
 for n,o in baseline.items():
  assert o.keys()==g[n].keys()
  for k,b in o.items():
   c=g[n][k]
   assert all(b[v]==c[v]for v in ('game','seat','seed','civ'))
   dif={v for v in set(b)|set(c) if v not in {'cpu_secs','secs','genome'} and b.get(v)!=c.get(v)}
   if dif:delta.update(dif);wrong+=1
   if k!='game':assert b['genome']==c['genome']
 report=compare([(o['game'],g[n]['game']) for n,o in baseline.items()]);print(key,report['base_wins'],report['arm_wins'],report['changed'],wrong,delta.most_common(2))
 out[key]=dict(wrong=wrong,fields=delta,paired=report)
 if key!='00':assert wrong==0
if len(out)==4:(LAB/'monument-grid.json').write_text(json.dumps(out,indent=1)+'\n')
