from study import *
from victory_gene_recovery import plan
import tempfile
for l in refs:
 x,y=target(l)
 mid=load_old('20261128T'+('023758'if l=='science'else '021336'))
 with tempfile.TemporaryDirectory() as folder:
  q=plan(binary,Path(folder)/l,dict(pre=x,middle=mid,post=y))
  print(l,q['hashes'],len(q['dropped']),q['already_present'],q['displaced'])
  for name,h in q['hashes'].items():
   if name=='deployment':continue
   assert make(l,name).hash==h
   for k in ['with','without']:
    p=Path(folder)/l/name/(k+'.txt')
    other=make(l,name).path/p.name
    assert p.exists()==other.exists() and (not p.exists() or p.read_bytes()==other.read_bytes()),(l,name,k)
