"""Produce a private, path-free inventory of the source trees, recorded hashes, profile settings and rule lists."""
import json,sys,subprocess,hashlib,shutil,os
from pathlib import Path
from pairs import digest,LAB
wd=Path(os.environ['PYTHONPATH'].split(':')[0]).parent.resolve()
def git(*args):return subprocess.check_output(['git','-C',str(wd),*args])
def sha(id):return git('rev-parse',id).decode().strip()
def read(p):return json.loads(Path(p).read_text())
root=LAB/'reproduce';root.mkdir(exist_ok=True)
params={};patches={}
for k in ['slot','mach','repair','plot','wall','guard','uu','bundle']:
 old=(LAB/('source-'+k+'-before.txt')).read_text().strip()
 parent=sha(old+'^1');assert sha(parent+'^{tree}')==sha(old+'^{tree}')
 originals=(LAB/(k+'-review.patch' if k!='bundle' else 'bundle.patch'))
 if k!='bundle':
  test=(LAB/(k+'-commit')).read_text().strip()
  assert git('diff','--binary',old,test)==originals.read_bytes()
 else:
  test=None
  assert digest(originals)==read(LAB/'bundle-whole/manifest.json')['patch']
 patches[k]=dict(parent=parent,base_id=old,patch=originals.name,patch_sha256=digest(originals),candidate=test)
 shutil.copyfile(originals,root/originals.name)
for k,ref,second in [('feudal-pilot','8ada2bb36d',False),('feud-science','e1489a49eb',True)]:
 old=sha(ref+('^2'if second else '^1'));base=old if second else sha(old+'^1')
 assert sha(old+'^{tree}')==sha(base+'^{tree}')
 dest=root/(k+'.patch')
 dest.write_bytes(git('diff','--binary',old,ref))
 patches[k]=dict(parent=base,base_id=old,patch=dest.name,patch_sha256=digest(dest),candidate=sha(ref))
 if not second:patches[k]['note']='The local pilot had uncommitted changes. This patch is the first committed version. Its binary identity with the local working build is unverified.'
for note,p in patches.items():
 dest=root/p['patch']
 assert '/Users/' not in dest.read_text()
 ws=LAB/'working-trees';ws.mkdir(exist_ok=True)
 # Never write the shared index. Only check the patch against its original source.
 idx=ws/(note+'.idx')
 env=dict(os.environ,GIT_INDEX_FILE=str(idx))
 for cmd in [['read-tree',p['parent']],['apply','--cached','--check',str(dest)]]:
  subprocess.run(['git','-C',str(wd),*cmd],env=env,check=True)
 idx.unlink()
def register(file):
 h=digest(file);target=root/'rules'/(h+'.txt')
 target.parent.mkdir(exist_ok=True)
 if not target.exists():shutil.copyfile(file,target)
 assert digest(target)==h
 return h
def header(p):
 with Path(p).open()as f:q=json.loads(f.readline())
 assert q['kind']=='header'
 return {k:q['build'][k]for k in ('commit','dirty','binary_sha256','genes_sha256')if k in q['build']}
catalog=read(LAB/'verified-primary.json')
for q in catalog['results']:
 n=q['name'];d=LAB/n;m=read(d/'manifest.json')
 a={k:q[k]for k in ('comparisons','maps','pairs','games','source','profile','proof')}
 if q['comparisons']=='source':
  k=n.split('-')[0];assert a['source']==patches[k]['base_id']
  test=read(d/'test-000.cmd');base=read(d/'base-000.cmd')
  a.update(patch_key=k,baseline=register(d/'genome.txt'),settings=m['options'],starts=[m['start']],per_start=m['n'],base_binary=m['arms'][base[0]],test_binary=m['arms'][test[0]],slices=m['n']//16)
  assert a['base_binary']!=a['test_binary']
 else:
  doc=read(LAB/(n+'.paired.json'));blocks=m.get('confirm_runs',[m]);b=blocks[0]
  h=header(b['baseline_jsonl']);key=None;revision=a['source']
  for block in blocks:
   files=[block['baseline_jsonl']]+[o['jsonl']for o in block['arms']]
   assert all(header(path)==h for path in files)
  if n in ('feudal-pilot','feudal-unassisted'):
   key='feudal-pilot';assert h['dirty']and h['commit']==patches[key]['base_id']
  else:
   assert not h['dirty']and h['commit']==revision
   if n in ('feud-science','feud-whole'):
    key='feud-science';assert h['commit']==patches[key]['candidate']
   elif revision.startswith('5edb512d6e'):
    assert sha(revision+'^{tree}')==sha(revision+'^1^{tree}')
    revision=sha(revision+'^1')
  a.update(baseline=register(d/'genome_baseline.txt'),settings=doc['args'],starts=[o['start_seed']for o in blocks],per_start=b['games'],header=h,rule_arms={})
  if key:a['patch_key']=key
  else:a['checkout']=revision
  tags=lambda f:set(f.read_text().split())
  for label,z in doc['by_tag'].items():
   f=d/('genome_'+label+'.txt');x=tags(d/'genome_baseline.txt');y=tags(f)
   assert x-y==set(z['removed'])and y-x==set(z['added'])
   a['rule_arms'][label]=dict(rules=register(f),removed=z['removed'],added=z['added'])
 assert a['baseline']==q['baseline']
 params[n]=a
result=dict(patches=patches,batches=params,totals=catalog['totals'])
s=json.dumps(result,indent=1,sort_keys=True)+'\n';assert '/Users/'not in s and 'mbp-m5-'not in s
(root/'settings.json').write_text(s)
print('Recorded',len(params),'batches,',len(patches),'patches and',len(list((root/'rules').glob('*.txt'))),'distinct rule lists.')
