from study import *
import random, resource
def simulate(lane,name,stage,start,n,jobs=4,options=None):
 arm=make(lane,name)
 dirname=d/stage/lane
 dirname.mkdir(parents=True,exist_ok=True)
 filename=dirname/(name+'.jsonl')
 if options is None:options=[]
 args=options.copy()
 if lane=='culture':args+=['--stop-at-first-victory']
 spec=dict(cmd=arm.cmd+args,sha=sha(),commit=base_sha,stage=stage,lane=lane,arm=arm.arm)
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
def run(stage,first,n,block,groups,jobs,options):
 for i in range(0,n,block):
  reps=[(l,a) for l,ls_ in groups.items() for a in ls_]
  if i:random.Random(first+i).shuffle(reps)
  for lane,name in reps:
   simulate(lane,name,stage,first+i,min(n-i,block),jobs,options)
if __name__=='__main__':
 stage,seed,n,block,jobs,science,culture,*options=sys.argv[1:]
 groups={l:k.split(',') for l,k in (('science',science),('culture',culture)) if k!='-'}
 run(stage,int(seed),int(n),int(block),groups,int(jobs),options)
