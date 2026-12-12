from readlive import *
import subprocess
paths={}
for r,s in get():
 if not s:paths['runs/'+r['tag']+'/summary.json']=r['tag']
# blobless checkout: batch only the requested summaries
tree=subprocess.check_output(['git','ls-tree','-r',ref,'--','runs'],text=True)
oids={p:v.split()[2] for l in tree.splitlines() for v,p in [l.split('\t',1)] if p in paths}
print('wanted',len(paths),'present',len(oids),flush=True)
if oids:
 subprocess.run(['git','fetch','--quiet','--no-tags','--no-write-fetch-head','--no-recurse-submodules','--filter=blob:none','origin','--stdin'],text=True,input=''.join(x+'\n' for x in oids.values()),check=True)
for p,b in ls.tree_blobs(repo,ref,list(oids)):
 (d/'live'/paths[p]).write_bytes(b)
print('missing',sum(not s for r,s in get()))
