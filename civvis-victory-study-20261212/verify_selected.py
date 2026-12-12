from study import *
from victory_gene_recovery import plan
import tempfile
flags=json.loads((d/'flag-audit.json').read_bytes())
pool=json.loads((d/'selection.json').read_bytes())
for lane in refs:
 x,y=target(lane)
 mid=load_old('20261128T'+('023758'if lane=='science'else '021336'))
 groups={'Nov12','Nov28',lane.title()}
 desired={g['tag']for g in pool if set(g['groups'])&groups}-set(flags[lane]['base']['on'])
 with tempfile.TemporaryDirectory() as tmp:
  root=Path(tmp)/lane
  q=plan(binary,root,dict(pre=x,middle=mid,post=y),tuple(sorted(desired)))
  print(lane,len(desired),q['hashes'])
  for n,h in q['hashes'].items():
   if n=='deployment':continue
   a=make(lane,'laneFields' if n=='selected'else n)
   assert a.hash==h
   for k in ['with','without']:
    path=root/n/(k+'.txt')
    ref=a.path/path.name
    assert path.exists()==ref.exists()and(not path.exists()or path.read_bytes()==ref.read_bytes()),(lane,n,k)
