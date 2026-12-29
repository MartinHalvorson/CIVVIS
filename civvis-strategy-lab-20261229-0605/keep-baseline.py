"""Retain the exact before binaries and remove only the corresponding generated target after the PR is merged."""
from pairs import LAB,digest
import sys,shutil,json,os
def keep(k):
 assert LAB==LAB.resolve() and LAB.name=='civvis-strategy-lab-20261229-0605'and k in {'slot','repair','guard','wall','uu','plot'}
 before=LAB/(k+'-pre');t=before/'target'
 m=json.load((LAB/(k+'-merged.json')).open());assert m['state']=='MERGED' and m['mergeCommit']['oid']
 t2=LAB/'tested-bins'/k;assert (t2/'SHA256').is_file()
 assert before.resolve()==before and not (before/'.git').exists() and (before/'Cargo.toml').is_file()
 b=LAB/'tested-bins'/(k+'-base');b.mkdir(exist_ok=True);manifest={}
 lines=(LAB/(k+'-before.sha256')).read_text().splitlines()
 if k=='repair':lines+=(LAB/'repair-control-orders.sha256').read_text().splitlines()
 for l in lines:
  h,path=l.split();assert path in ('target/ci/civvis_orders','target/ci/gene_screen');v=before/path;out=b/v.name
  if t.exists():
   assert digest(v)==h
   if not out.exists():shutil.copy2(v,out)
  assert digest(out)==h
  manifest[out.name]=h
 assert len(manifest)==2
 (b/'SHA256').write_text(''.join(h+'  '+n+'\n' for n,h in manifest.items()))
 if t.is_dir():
  assert t.resolve()==t and (t/'ci').is_dir()
  shutil.rmtree(t)
 print(k,'baseline retained with matching hashes')
for k in sys.argv[1:]:keep(k)
