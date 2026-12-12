from runner import *
from flagcheck import probe
groups={'science':['every-pad-holds-its-queue'],'culture':['swap_parity-upgrades-before-it-buys-3']}
if __name__=='__main__':
 assert (d/'equivalence.ok').read_text().strip()==sha()
 path=d/'flag-audit.json'
 data=json.loads(path.read_bytes())
 for lane,ls in groups.items():
  base=set(data[lane]['base']['on'])
  for name in ls:
   a=make(lane,name)
   v=probe(lane,name)
   on=set(v['on'])
   print(lane,name,'plus',on-base,'minus',base-on,'reported',set(a.active)-make(lane,'base').active,flush=True)
   assert on-base=={name.removeprefix('swap_')}
   assert base-on<=({'parity-upgrades-before-it-buys'}if lane=='culture'else set())
   v.update(plus=sorted(on-base),minus=sorted(base-on))
   if name in data[lane]:assert data[lane][name]==v
   data[lane][name]=v
 if 'check'in sys.argv:
  tmp=path.with_suffix('.new-lane')
  tmp.write_text(json.dumps(data,sort_keys=True,indent=1)+'\n');tmp.replace(path)
 if 'run'in sys.argv:
  run('pilot',121288000,48,12,groups,2,[])
