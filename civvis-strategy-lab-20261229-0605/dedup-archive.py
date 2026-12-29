"""Release exact duplicate offline report copies in this run's scratch source exports. Keep the original objects and all run evidence."""
from pathlib import Path
import json,subprocess,hashlib,os,sys
root=Path(os.environ['LAB'])
assert root.name=='civvis-strategy-lab-20261229-0605' and root.parent==Path.home()
for lab in sys.argv[1:]:
 assert lab in {'wall','plot','guard','slot','repair','uu','mach','feudal','slot-trace','growth-study','board-study'}
 src=root/(lab if '-' in lab else ('feud' if lab=='feudal' else lab)+'-pre')
 assert src.is_dir() and not (src/'.git').exists() and src.resolve()==src and (src/'Cargo.toml').exists()
 rev=(root/({'slot-trace':'source-slot-before.txt','board-study':'source-feudal.txt','growth-study':'source-baseline.txt'}[lab] if '-' in lab else 'source-feudal.txt' if lab=='feudal' else 'source-'+lab+'-before.txt')).read_text().strip()
 saved=0;log=[]
 tree=subprocess.check_output(['git','ls-tree','-r','-z',rev,'--','docs/eval','docs/gene_screens'])
 for line in tree.split(b'\0'):
  if not line:continue
  meta,path=line.split(b'\t',1);mode,obj,sha=meta.split()
  if mode!=b'100644' or obj!=b'blob':continue
  name=path.decode();p=src/name
  if not p.is_file() or p.resolve()!=p or p.stat().st_size<100000:continue
  assert p.is_relative_to(src/'docs/eval') or p.is_relative_to(src/'docs/gene_screens')
  n=p.stat().st_size;dig=hashlib.sha1(('blob '+str(n)+'\0').encode())
  with p.open('rb') as f:
   for b in iter(lambda:f.read(1024*256),b''):dig.update(b)
  if dig.hexdigest()!=sha.decode():continue
  log.append([name,n,sha.decode()]);p.unlink();saved+=n
 if log:(root/('archived-duplicates-'+lab+'.json')).write_text(json.dumps(dict(original_commit=rev,exact_git_blobs=log),indent=1)+'\n')
 print(lab,len(log),round(saved/2**30,2),'GiB removed that remains in git',flush=True)
