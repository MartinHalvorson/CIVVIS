from runner import *
import runner
from flagcheck import probe
groups={
 'science':'returnCampus swap_campus-claims-the-free-slot returnDeterrence no_deterrence-trusts-a-friend'.split(),
 'culture':'returnCampus swap_campus-claims-the-free-slot returnDeterrence no_deterrence-trusts-a-friend'.split()}
mapping={'returnCampus':'campus-claims-the-free-slot-2','returnDeterrence':'deterrence-trusts-a-friend'}
@lru_cache(maxsize=None)
def candidate(lane,name):
 if name in mapping:
  return Arm(lane,name,remove=dropped(lane)-{mapping[name]})
 return make(lane,name)
runner.make=candidate
def check():
 path=d/'flag-audit.json'
 allflags=json.loads(path.read_bytes())
 for l,names in groups.items():
  baseline=set(allflags[l]['base']['on']); pulled=set(allflags[l]['withdraw']['on'])
  for n in names:
   a=candidate(l,n)
   f=probe(l,n)
   fields=set(f['on'])
   if n in mapping:
    assert fields-pulled=={mapping[n]} and not pulled-fields
   if n.startswith('no_'):
    assert baseline-fields=={n[3:]} and not fields-baseline
   if n.startswith('swap_'):
    assert fields-baseline=={n[5:]} and baseline-fields=={n[5:]+'-2'}
   f.update(plus=sorted(fields-baseline),minus=sorted(baseline-fields))
   if n in allflags[l]:assert f==allflags[l][n]
   allflags[l][n]=f
   print(l,n,len(fields),len(fields^pulled),len(fields^baseline),flush=True)
  for t in mapping.values():
   assert baseline-set(allflags[l]['no_'+t]['on'])=={t}
   assert not set(allflags[l]['no_'+t]['on'])-baseline
 if sys.argv[1:] and sys.argv[1]=='check':
  temp=path.with_suffix('.update')
  temp.write_text(json.dumps(allflags,sort_keys=True,indent=1)+'\n')
  temp.replace(path)
if __name__=='__main__':
 assert (d/'equivalence.ok').read_text().strip()==sha()
 check()
 if 'run'in sys.argv:
  for i in range(0,48,12):
   pairs=sorted((j,l,t)for l,names in groups.items()for j,t in enumerate(names))
   if i:random.Random(112792+i).shuffle(pairs)
   for j,l,t in pairs:simulate(l,t,'pilot',121288000+i,12,int((d/'factor.jobs').read_text()))
