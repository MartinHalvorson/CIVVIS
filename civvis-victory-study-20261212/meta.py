from study import *
import math
from statistics import mean,median,NormalDist
from collections import namedtuple
def batches():
 out=[]
 for p in sorted(Path('docs/gene_screens').glob('2026-1*-*.json')):
  if p.name[:10]<'2026-11-20':continue
  j=json.loads(p.read_bytes())
  if not isinstance(j,dict) or j.get('shape')!='standard' or not j.get('continuous_batch_timing'):continue
  t=j['continuous_batch_timing']['started_at']
  gp=j["profile"]
  assert gp["design"]=='independent' and gp["players"]==6 and gp["speed"]=='online' and gp["difficulty"]=='prince'
  assert gp['target_mix']=='civvis,science,culture,religion,diplomatic,domination,score', gp["target_mix"]
  assert j['seats']==j['games']*6
  seed=j["batch"]["seed_window_played"]
  assert all(not (prev['seed'][0]<=seed[1] and prev['seed'][1]>=seed[0]) for prev in out)
  gid=gp["build"]["commit"]
  assert not gp["build"]["dirty"]
  c=t>'2026-11-28T02:44:39Z'
  r='mask' if gp.get("victory_mask") else 'new' if t>='2026-12-06' else 'mid' if t>='2026-12-04' else 'post' if c else 'old'
  keys=('win_delta_pp','win_se_pp','adjusted_pp','adjusted_se_pp','share_delta_pp','share_se_pp','compute_cost_pct','compute_cost_se_pct','time_cost_pct','time_cost_se_pct','science_pace')
  out.append(dict(seed=seed,gid=gid,t=t,p=p.name,r=r,games=j['games'],genes={g['tag']:{k:g.get(k) for k in keys} for g in j['genes']},ends=j['endings']))
 return sorted(out,key=lambda b:b['t'])
def show_windows(bs):
 for r in ('old','post','mid','new','mask'):
  sets=[b for b in bs if b["r"]==r]
  n=sum(b['games'] for b in sets)
  counts=Counter()
  for b in sets:
   counts.update({k:v['games'] for k,v in b['ends']['by_kind'].items()})
  print(r,len(sets),n,' '.join(f"{k} {c} ({100*c/n:.1f}%)" for k,c in counts.most_common(5)))
def stat(bs,t,dk='win_delta_pp',sk='win_se_pp',period=None):
 x=[]
 for b in bs:
  if period and b['r'] not in period: continue
  g=b['genes'].get(t)
  if not g:continue
  if dk=='science_pace':delta,se=g[dk]['diff'],g[dk]['se']
  else:delta,se=g.get(dk),g.get(sk)
  if delta is None or not se or se<=0:continue
  x.append((delta,se))
 if not x:return (0,0,0,0,0)
 w=sum(1/s**2 for v,s in x); se=1/math.sqrt(w);m=sum(v/s**2 for v,s in x)/w
 return (m/se,m,se,len(x),sum(v>0 for v,s in x))
def report(bs):
 bs=[b for b in bs if b['r']!='old']
 print(len(bs),sum(b["games"] for b in bs))
 arr=[]
 for t in set().union(*(b['genes'] for b in bs)):
  z,m,se,n,pos=stat(bs,t)
  adj=stat(bs,t,'adjusted_pp','adjusted_se_pp')
  late=stat(bs,t,period=('new','mask'))
  recent=stat(bs[-5:],t)
  early=stat(bs[:len(bs)//2],t)
  test=stat(bs[len(bs)//2:],t)
  compute=stat(bs,t,'compute_cost_pct','compute_cost_se_pct')
  tech=stat(bs,t,'science_pace')
  arr.append(dict(t=t,z=z,m=m,se=se,n=n,pos=pos,adj=adj[0],late=late[0],recent=recent[0],early=early[0],test=test[0],compute=compute[1],tech=tech[0],hold=t in genes.OPERATOR_DEFAULT_OFF,cut=t in held,live=t in defaults|set(common)))
 arr=sorted(arr,key=lambda r:-r['z'])
 (d/'metas.json').write_text(json.dumps(arr))
 tags=set(held)
 print('tag   z  pp se  +/n   adj_z  early_z  late_z  last5_z  cost%  science_pace_z')
 for r in arr:
  t=r['t']
  if (t in tags and abs(r['z'])>1.5) or (t not in tags and (t in (dropped('science')|dropped('culture'))-defaults-set(common) or (any(part in t for part in ('industry-','research','campus-','culture-','science-','band-','tourism-')) and abs(r['z'])>=2.0))):
   print(f" {t:44s} {r['z']:+.2f} {r['m']:+.3f} {r['se']:.2f} {r['pos']:2d}/{r['n']:2d}  {r['adj']:+5.2f} {r['early']:+5.2f} {r['test']:+5.2f} {r['recent']:+5.2f} {r['compute']:+5.2f} {r['tech']:+5.2f}", 'held' if r['hold'] else '', 'live' if r['live'] else '')
if __name__=='__main__':
 bs=batches()
 (d/'batches.json').write_text(json.dumps(bs))
 show_windows(bs)
 report(bs)
