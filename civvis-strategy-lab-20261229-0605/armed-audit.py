"""Measure the survival and economic consequences. Positive changes are after minus before, measured as played."""
from pairs import LAB,summary,digest,load_rows,compare
from pathlib import Path
import json,sys,collections as C,statistics as S
flag='outgunned-seat-opens-armed'
def read(p):return json.loads(Path(p).read_text())
def gen(name):
 root=LAB/name;meta=read(root/'manifest.json')
 if (root/'proof.json').exists():
  proof=read(root/'proof.json')
  assert digest(root/'proof.json')==read(root/'results.json')['proof_hash']
  tags=set((root/'genome.txt').read_text().split())
  assert flag in tags
  for h in range(meta['n']//16):
   seeds=range(meta['start']+h,meta['start']+meta['n'],meta['n']//16)
   a,b=(root/f"{s}-{h*16:03}.jsonl"for s in ['base','test'])
   for p in (a,b):assert digest(p)==p.with_suffix('.sha256').read_text().strip()
   l,r=(load_rows(p,tags,seeds)[1]for p in (a,b))
   z={row['seed']:row for row in proof}
   for s in l:
    assert l[s]['civ']==r[s]['civ']==z[s]['civ']==meta['options'][-1]
    assert [l[s]['win'],r[s]['win']]==z[s]['win']
    yield l[s],r[s],h
 else:
  doc=read(LAB/(name+'.paired.json'));assert doc['by_tag'][flag]['removed']==[flag]
  tags=set((root/'genome_baseline.txt').read_text().split());assert flag in tags
  for i,b in enumerate(meta.get('confirm_runs',[meta])):
   s=range(b['start_seed'],b['start_seed']+b['games']);p=b['baseline_jsonl'];q=next(v['jsonl']for v in b['arms']if v['tag']==flag)
   for f in (p,q):assert digest(f)==doc['hashes'][Path(f).name]
   l=load_rows(p,tags,s)[1];r=load_rows(q,tags-{flag},s)[1]
   for k in s:
    assert l[k]['seat']==r[k]['seat'] and l[k]['player_target']==r[k]['player_target'] and l[k]['civ']==r[k]['civ']
    yield l[k],r[k],i
def metric(items,field):
 v=[(u,w) for a,b,_ in items if (u:=field(a)) is not None and (w:=field(b)) is not None]
 if not v:return dict(n=0,mean=None,se=None)
 return dict(**summary([b-a for a,b in v]),before=S.mean(a for a,b in v),after=S.mean(b for a,b in v))
def aggregate(rows):
 win=lambda a:100*int(a['win'])
 out={'win':metric(rows,win),'cities_lost_100':metric(rows,lambda a:a.get('cities_lost_100')),'turns':metric(rows,lambda a:a['turn'])}
 out['flips']=C.Counter(f"{int(a['win'])}->{int(b['win'])}"for a,b,h in rows)
 out['first_diff']=C.Counter(str(next((t for t in sorted(set(a['trace'])&set(b['trace']))if a['trace'][t]!=b['trace'][t]),'same'))for a,b,h in rows)
 for t in (30,40,50,60,80,100):
  snapped=[(a['trace'][t],b['trace'][t],h)for a,b,h in rows if t in a['trace'] and t in b['trace']]
  if not snapped:continue
  z={'held':metric(snapped,lambda v:100*int(bool(v['alive']and v['cities']>0)))}
  for k in ['population','fighters','cities','production','military','science','culture','units_lost','districts','walled']:
   z[k]=metric(snapped,lambda o:o[k])
  out[t]=z
 return out
def F(z):return '%.2f±%.2f'%(z['mean'],z['se']or 0)
def audit(names):
 rows=[item for name in names for item in gen(name)]
 assert len({a['seed']for a,b,h in rows})==len(rows)
 a=aggregate(rows)
 print(names,len(rows),'wins',int(sum(x['win'] for x,y,i in rows)),int(sum(y['win']for x,y,i in rows)),F(a['win']),'loss100',F(a['cities_lost_100']),a['flips'])
 for t in (60,80,100):
  print(t,a[t]['held']['n'],*(k+' '+F(a[t][k])for k in ('held','cities','production','science','military')))
 a['names']=names
 a['blocks']={h:aggregate([r for r in rows if r[2]==h])for h in sorted(set(x[2] for x in rows))}
 a['lanes']={l:aggregate([r for r in rows if r[0]['player_target']==l])for l in sorted(set(r[0]['player_target']for r in rows))}
 (LAB/('_'.join(names)+'.armed.json')).write_text(json.dumps(a,indent=1)+'\n')
for n in sys.argv[1:]:audit(n.split('+'))
