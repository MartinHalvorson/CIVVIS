from package_study import *
from late import readpaper
import re
ref=subprocess.check_output(['git','rev-parse',sys.argv[1]],text=True).strip()
listing=subprocess.check_output(['git','ls-tree','--name-only',ref+':docs/gene_screens'],text=True).splitlines()
sources=[]
later=read(out/'later.json')
for f in sorted(listing,key=lambda n:n[-26:]):
 m=re.search(r'standard-continuous-\d+-total-seats-(\d{8}T\d+Z)-([0-9a-f]{4})\.json$',f)
 if not m or m[1]<'20261212T003005Z':continue
 dest=d/('7048.json'if f==Path(later['path']).name else m[2]+'.json')
 rel='docs/gene_screens/'+f
 content=subprocess.check_output(['git','show',ref+':'+rel])
 if dest.exists():assert dest.read_bytes()==content
 else:dest.write_bytes(content)
 try:doc,genes=readpaper(dest)
 except AssertionError:print('excluded dirty or overlapping',f);continue
 cycle=doc['profile']['victory_mask']
 if cycle!=later['mask']:print('excluded different conditions',f);continue
 if f==Path(later['path']).name:assert full(dest)==later['sha256']
 n=doc['games']
 print(f[-26:],n,doc['batch']['seed_window_played'],flush=True)
 sources.append((doc['batch']['seed_window_played'][0],dict(revision=ref,path=rel)))
sources=[q for a,q in sorted(sources)]
assert sources[0]['path']==later['path'] and sources[1]['path'].endswith('T043548Z-0803.json')
later['revision']=ref
dump_json(out/'later.json',later)
dump_json(d/'other_studies.json',sources[2:])
