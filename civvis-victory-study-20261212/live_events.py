from readlive import *
import subprocess as sp,gzip,io
def selected(r,s):
 if not s or ls.level(r['difficulty'])!=8 or not s.get('genome_treatments') or r['utc']<'2026-11-16':return False
 if r['target']=='culture':return not (s.get('seat') or {}).get('rival_mods')
 return r['tag'].startswith('civvis-t11-') or r['outcome']=='win' and ls.victory_name(r)=='Science'
def requests():
 gs=json.loads((d/'rows.json').read_text()); paths={}
 for g in gs:
  last=ls.last_segment(g)['tag']
  p=d/'live'/last
  if not p.exists(): continue
  s=json.loads(p.read_bytes())
  if not selected(g['row'],s):continue
  for tag in set(r['tag'] for r in g['runs'])|{g['key']}:
   paths[f'runs/{tag}/events.jsonl.gz']=g['key']
 return paths
def cache():
 paths=requests()
 files=sp.check_output(['git','ls-tree','-r',ref,'--','runs'],text=True)
 items={p:v.split()[2] for l in files.splitlines() for v,p in [l.split('\t',1)] if p in paths}
 oids=sorted(set(items.values()))
 data=sp.check_output(['git','cat-file','--batch-check'],env=dict(os.environ,GIT_NO_LAZY_FETCH='1'),input=''.join(oid+'\n' for oid in oids),text=True)
 missing=[oid for oid,l in zip(oids,data.splitlines(),strict=True) if l.endswith(' missing')]
 print(len(paths),'selected',len(items),'held',len(missing),'need cache',flush=True)
 for i in range(0,len(missing),30):
  sp.run(['git','fetch','--quiet','--no-tags','--no-write-fetch-head','--no-recurse-submodules','--filter=blob:none','origin','--stdin'],text=True,input=''.join(x+'\n' for x in missing[i:i+30]),check=True)
  print(i+len(missing[i:i+30]),'cached',flush=True)
 (d/'event_paths.json').write_text(json.dumps({p:[paths[p],v] for p,v in items.items()}))
if __name__=='__main__':cache()
