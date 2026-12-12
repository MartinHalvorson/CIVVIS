from runner import *
from flagcheck import probe
assert (d/'equivalence.ok').read_text().strip()==sha()
path=d/'flag-audit.json'
data=json.loads(path.read_bytes())
lane=sys.argv[1]
for name in sys.argv[2:]:
 a=make(lane,name)
 b=probe(lane,name)
 on=set(b['on']);base=set(data[lane]['base']['on'])
 b.update(plus=sorted(on-base),minus=sorted(base-on))
 print(lane,name,b['plus'],b['minus'],flush=True)
 assert b['plus'] or b['minus']
 if name in data[lane]:assert data[lane][name]==b
 data[lane][name]=b
tmp=path.with_suffix('.flags-temp')
tmp.write_text(json.dumps(data,sort_keys=True,indent=1)+'\n');tmp.replace(path)
