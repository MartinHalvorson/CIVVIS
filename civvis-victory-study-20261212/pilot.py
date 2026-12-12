import runner
from runner import *
from copy import deepcopy
import victory_gene_recovery as v
import itertools
def normalize(r,original=False):
 r=deepcopy(r)
 r.pop('secs')
 r.pop('milestones',None)
 if r['first_victory'] is not None:
  v=r['first_victory']
  v.pop('our_alive',None)
  if original:
   v.pop('our_culture',None)
  else:
   v['our_culture'].pop('targeted_tourism',None)
 if original:r.pop('won_culture',None)
 for group in r['marks'].values():
  for mark in group:
   if original:
    for k in ['culture_race','tourism','theaters','faith']: mark.pop(k,None)
   else:
    mark['culture_race'].pop('targeted_tourism',None)
 return r
def validate(prior,after,original):
 n=0
 for seed in sorted(prior.keys()&after.keys()):
  a=normalize(prior[seed],original);b=normalize(after[seed],original)
  if a!=b:
   diffs=sorted(k for k in a.keys()|b.keys() if a.get(k)!=b.get(k))
   print('diff',seed,diffs,flush=True)
   (d/f'diff-{seed}.json').write_text(json.dumps([a,b],indent=1))
   raise ValueError('observer changed existing fields')
  n+=1
 return n
def initial():
 # Original standalone release versus the observer. On success these control rows are reused.
 for lane in refs:
  simulate(lane,'base','pilot',121288000,5,4)
  pre=v.read(d/(lane+'-control.jsonl'))
  after=v.read(d/'pilot'/lane/'base.jsonl')
  assert validate(pre,after,True)==5
  print('release control same on every old field except secs',lane,len(pre),flush=True)
 # Include one of each old release/ci historical sample on the new release binary.
 for lane in refs:
  for arm in ['pre','middle','post']:
   simulate(lane,arm,'equivalence',121280000,2,2)
   pre=v.read(d/'history'/lane/(arm+'.jsonl'))
   after=v.read(d/'equivalence'/lane/(arm+'.jsonl'))
   n=validate(pre,after,False)
   assert n==2
   print('two original historical CI rows matched the release build',lane,arm,n,flush=True)
 (d/'equivalence.ok').write_text(sha()+'\n')
def screening():
 assert (d/'equivalence.ok').read_text().strip()==sha()
 groups={
 'science':'base full defaults withdraw trimEcon support firstReview risk science-victory-drive'.split(),
 'culture':'base full defaults withdraw cutCore culture-deck-seats-the-great-person-cards earlyArts risk support firstReview cohort290'.split()}
 # Run the direct full restoration first in each lane.
 first=[(lane,name)for name in ['base','full']for lane in refs]
 extra=list(itertools.chain.from_iterable([(lane,name)for name in g if name not in ('base','full')]for lane,g in groups.items()))
 for i in range(0,48,12):
  seq=first+extra
  if i:random.Random(121288000+i).shuffle(seq)
  for l,t in seq:
   simulate(l,t,'pilot',121288000+i,12,5)
if __name__=='__main__':
 if 'skip-initial'not in sys.argv:initial()
 screening()
