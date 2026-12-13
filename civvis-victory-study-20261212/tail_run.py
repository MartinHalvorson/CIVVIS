"""Read a registered arm pair. Fail on drift before launching paired seed blocks."""
from pathlib import Path
from functools import lru_cache
from types import SimpleNamespace
import os,sys,random,resource,json,time,subprocess as sp
from hashlib import sha256
from package_study import read,full
d=Path(os.environ['C'])
base_sha=d.name
@lru_cache(maxsize=1)
def sha():return full(d/'race')
def write(path,text):
 if path.exists():assert path.read_text()==text
 else:path.write_text(text)
def make(lane,name):
 folder=d/'arms'/lane/name
 arm=read(folder/'arm.json')
 command=[str(d/'race'),'--strict-arm','--victory',lane,'--label',name]
 for k in ['with','without']:
  f=folder/(k+'.txt')
  if f.exists():command.extend(['--'+k,str(f)])
 got=json.loads(sp.check_output(command+['--arm'],stderr=sp.PIPE))
 assert got==arm
 return SimpleNamespace(cmd=command,arm=arm,hash=arm['hash'])
def simulate(lane,name,stage,start,n,jobs=4,options=None,*,rule_binary=None):
 arm=make(lane,name)
 dirname=d/(stage+'-tail')/lane
 dirname.mkdir(parents=True,exist_ok=True)
 filename=dirname/(name+'.jsonl')
 if options is None:options=[]
 args=options.copy()
 if lane=='culture':args+=['--stop-at-first-victory']
 binary_id=sha()
 if rule_binary is not None:
  assert stage=='removed'
  arm.cmd[0]=str(rule_binary)
  binary_id=full(rule_binary)
  assert json.loads(sp.check_output(arm.cmd+["--arm"],stderr=sp.PIPE))==arm.arm
 spec=dict(cmd=arm.cmd+args,sha=binary_id,commit=base_sha,stage=stage,lane=lane,arm=arm.arm)
 write(filename.with_suffix('.json'),json.dumps(spec,indent=1)+'\n')
 def seeds_done():
  s=set()
  if filename.exists():
   for l in filename.open():
    r=json.loads(l);assert r['seed'] not in s and r['arm']['hash']==arm.hash and r['commit']==base_sha
    s.add(r['seed'])
  return s
 want=set(range(start,start+n))
 missing=sorted(want-seeds_done())
 if not missing:return
 if (d/(stage+'.jobs')).exists():jobs=int((d/(stage+'.jobs')).read_text().strip())
 assert 1<=jobs<=12
 cmd=arm.cmd+args+['--out',str(filename),'--append','--seeds',','.join(map(str,missing)),'--jobs',str(jobs)]
 print(time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'launch',lane,name,stage,missing[0],len(missing),jobs,flush=True)
 def cpu():
  ru=resource.getrusage(resource.RUSAGE_CHILDREN)
  return ru.ru_utime+ru.ru_stime
 tic=time.monotonic()
 c=cpu()
 with filename.with_suffix('.log').open('ab') as log:
  sp.run(cmd,stdout=log,stderr=log,env=dict(os.environ,CIVVIS_COMMIT=base_sha),check=True)
 pc=cpu()-c
 with filename.with_suffix('.cpu').open('a') as f:
  print(json.dumps(dict(seeds=missing,jobs=jobs,seconds=pc,wall=time.monotonic()-tic)),file=f)
 assert want.issubset(seeds_done())
 print('done',lane,name,len(missing),round(time.monotonic()-tic,2),flush=True)

def run(stage,lane,jobs):
 protocol=read(d/stage/'protocol.json')
 spec=protocol['design']
 assert base_sha==spec['source'] and stage==spec['stage'] and sha()==protocol['sha256']
 args=spec.get('options',[])
 challenger=spec['variants'][lane]['name']
 names=['base',challenger]
 if 'secondary' in spec:
  names.append(spec['secondary'][lane]['name'])
  assert names[-1]=='resolved' and len(set(names))==3
 for name,check in zip(names,protocol['fields'][lane],strict=True):
  assert name==check['label'] and make(lane,name).hash==check['hash']
 block=spec['block']
 n=spec['n']
 pace=d/(stage+'-tail-'+lane+'.jobs')
 assert spec['role']=='primary' and n==2560 and block==32 and spec['first']==121300000
 for i in range(60*block,n,block):
  seq=names[:2]
  if bool((i//block)%2)==(lane=='culture'):seq.reverse()
  if len(names)>2:seq.insert(2 if (i//block)%2 else 0,names[2])
  for arm in seq:
   if pace.is_file():jobs=int(pace.read_text().strip())
   simulate(lane,arm,stage,spec['first']+i,min(block,n-i),jobs,args)
if __name__=='__main__':run(*sys.argv[1:3],int(sys.argv[3]))
