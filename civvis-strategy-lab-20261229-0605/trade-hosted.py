"""Trace snapshots are spaced ten turns apart. Cap delays for games without a sighting to avoid dropping deaths or unsuccessful starts."""
from pairs import LAB,digest,summary
import json,statistics as S,collections as C,sys,math
from pathlib import Path
def load(p):return json.loads(p.read_text())
def read(f,proof):
 assert digest(f)==proof['hashes'][Path(f).name]
 return {g['seed']:g for g in map(json.loads,open(f))if g['kind']=='game'}
def metrics(g):
 v={o['turn']:o for o in g['trace']}
 def first(k):
  return next((i for i in range(10,101,10) if i in v and v[i][k]>0),110)
 a,b=first('trade_capacity'),first('trade_routes')
 u={'win':100*g['win'],'first':b,'capacity':a,'lag':b-a,'route40':100*(b<=40),'seen100':100*(b<=100),'early_loss100':100*(g['turn']<=100 and not g['win']),'science_victory':100*(g['win'] and g['victory'].lower()=='science')}
 for t in [20,30,40,50,60,80,100]:
  for k in ['trade_capacity','trade_routes','trade_routes_foreign','route_gold','route_other_yields','treasury','net_gold','population','production','science','culture','cities','military','civilians_lost','units_lost']:
   u[k+str(t)]=v.get(t,{}).get(k)
  u['unfilled'+str(t)]=max(0,v[t]['trade_capacity']-v[t]['trade_routes']) if t in v else None
 return u
def paired(a,b):
 assert a.keys()==b.keys()
 def compare(k):
  vals=[(x[k],b[i][k])for i,x in a.items()if x[k]is not None and b[i][k] is not None]
  if not vals:return {'n':0}
  z=summary([y-x for x,y in vals]);z.update(a=S.mean(x for x,y in vals),b=S.mean(y for x,y in vals));return z
 return {k:compare(k)for k in next(iter(a.values()))}
def run(label):
 m=load(LAB/label/'manifest.json');d=load(LAB/(label+'.paired.json'));stats={}
 for tag,e in d['by_tag'].items():
  base={};test={}
  for r in m.get('confirm_runs',[m]):
   a=read(r['baseline_jsonl'],d);b=read(next(item for item in r['arms']if item['tag']==tag)['jsonl'],d)
   assert a.keys()==b.keys() and not a.keys()&base.keys()
   base.update(a);test.update(b)
  assert len(base)==e['n'];q=paired({i:metrics(g)for i,g in base.items()},{i:metrics(g)for i,g in test.items()});stats[tag]=q
  assert abs(q['win']['mean']-e['win_pp']['mean']) <.001
  print(tag,*[k+f" {q[k]['mean']:+.2f} +/-{q[k]['se']:.2f}"for k in ('first','trade_routes60','trade_routes100','production100','win')])
 (LAB/(label+'-trade.json')).write_text(json.dumps(stats,indent=1)+'\n')
for label in sys.argv[1:]:run(label)
