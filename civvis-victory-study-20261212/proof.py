"""Project control identities and trace switch state without shipping machine paths."""
from package_study import *
import copy, difflib, shutil

def compatibility():
 from pilot import normalize
 from victory_gene_recovery import read
 rows=[]
 def check(before,after,original,arm,lane):
  a,b=read(before),read(after)
  common=sorted(a.keys()&b.keys())
  assert len(common)==(5 if original else 2)
  for s in common:
   x=normalize(a[s],original);y=normalize(b[s],original)
   assert x==y
   rows.append(dict(test='vanilla'if original else'history',lane=lane,arm=arm,seed=s,old_sha256=digest(x),observed_sha256=digest(y)))
 for lane in ['science','culture']:
  check(d/(lane+'-control.jsonl'),d/'pilot'/lane/'base.jsonl',True,'base',lane)
  for name in ['pre','middle','post']:
   check(d/'history'/lane/(name+'.jsonl'),d/'equivalence'/lane/(name+'.jsonl'),False,name,lane)
 if (d/'short-check.csv').exists():
  with (d/'short-check.csv').open()as infile:rows.extend(list(csv.DictReader(infile)))
 dump_csv(out/'equivalence.csv',rows)
 print('bridged',len(rows))
 files={'control':'control','history':'early_race','release':'race','early':'quick','switches':'flags','native':'decider'}
 checks={k:full(d/v) for k,v in files.items()}
 dump_json(out/'binaries.json',checks)
 path='src/bin/science_race.rs'
 base=subprocess.check_output(['git','show','342f7659d8:'+path],text=True)
 for name,src in [('early',d/'quick.rs'),('observer',d/'science_race.rs')]:
  patch=''.join(difflib.unified_diff(base.splitlines(keepends=True),src.read_text().splitlines(keepends=True),fromfile='a/'+path,tofile='b/'+path))
  (out/(name+'-probe.diff')).write_text(patch)
 shutil.copyfile(d/'flaggen.py',out/'flaggen.py')
def provenance():
 hist=read(d/'ledgerversions.json')
 base=None;rows=[]
 for line in (d/'ledgerversions.txt').read_text().splitlines()[::-1]:
  rev,date=line[:10],line[11:21]
  if rev not in hist:continue
  new=set(hist[rev])
  rows.append(dict(commit=rev,day=date,size=len(new),added=' '.join(sorted(new-(base or set()))),removed=' '.join(sorted((base or set())-new))))
  base=new
 dump_csv(out/'rotation.csv',rows)
 on=set(t for r in rows for t in r['removed'].split())
 assert len(on)==305 and len(rows)==101
 b=read(d/'7048.json')
 info=dict(revision='0ac06c0fcf674e6c167f9e0b03f6827623e0bbf9',path='docs/gene_screens/2026-12-12-standard-continuous-52614-total-seats-20261212T003005Z-08b6.json',sha256=full(d/'7048.json'),build=b['profile']['build']['commit'],games=b['games'],mask=b['profile']['victory_mask'],window=b['batch']['seed_window_played'])
 dump_json(out/'later.json',info)
 print('gene deployment changes',len(rows),'later games',info['games'])
def switches():
 flags=read(d/'flag-audit.json')
 rows=[]
 for lane,arms in flags.items():
  root=out/'arms'/lane
  for path in sorted(root.glob('*/arm.json')):
   name=path.parent.name
   f=arms[name];report=set(read(path)['active'])
   assert (report-set(f['report_only']))|set(f['extra'])==set(f['on'])
   assert set(f['on'])==(set(arms['base']['on'])-set(f['minus']))|set(f['plus'])
   rows.append(dict(lane=lane,arm=name,on=len(f['on']),**{k:' '.join(v)for k,v in f.items()if k!='on'}))
 dump_csv(out/'switches.csv',rows)
 print('switch states',len(rows))
if __name__=='__main__':
 for arg in sys.argv[1:]:globals()[arg]()
