import json,os
from pathlib import Path
d=Path(os.environ['D'])
current=set(json.load(open('docs/gene_ledger.json'))['rules']['deployment_genome'])
header=json.loads(next(open(d/'model/current/121810000.jsonl')))
hist=json.load(open(d/'ledgerversions.json'))
versions=list(hist)
def cut(commit):
 prev=versions[versions.index(commit)-1]
 return set(hist[prev])-set(hist[commit])
a=cut('fa29ddc336');b=cut('28d24b3ee1');assert len(a)==len(b)==68
fields=set(header['genes'])
assert not (current|a|b)-fields
for key,extra in [('priorBase',set()),('priorLate',b),('priorBoth',a|b)]:
 import genes
 wins={r['t']:r['m'] for r in json.loads((d/'metas.json').read_bytes())}
 x=current | extra
 for family in header['families']:
  f=set(family)
  if not extra&f:continue
  if current&f:chosen=current&f
  else:chosen={genes.family_head([t for t in family if t in extra],wins)}
  assert len(chosen)==1 and chosen<=x
  x=(x-f)|chosen
 assert all(len(set(f)&x)<=1 for f in header['families'])
 (d/(key+'.txt')).write_text('\n'.join(sorted(x))+'\n')
 others=fields.copy()
 shifts={}
 grouped=[set(t) for t in header['families']]
 for family in grouped:others-=family
 for f in grouped+[{t}for t in sorted(others)]:
  old=0.75 if f&current else 0.25
  new=0.75 if f&x else 0.25
  prior=sum(header['prior'][header['genes'].index(t)]for t in f)
  if prior==.05:
   assert len(f)==1 and old==.25
   old=prior
   if not extra&f:new=prior
  assert abs(prior-old)<1e-10,(f,prior,old)
  if old!=new:shifts[' '.join(sorted(f))]=(old,new)
 print(key,'defaults',len(x),'flipped',len(x-current),'effective',len(shifts),'groups',sum(' ' in f for f in shifts),flush=True)
 (d/(key+'.changes')).write_text(json.dumps(shifts,indent=2)+'\n')
