from study import base_sha,d,digest,write,defaults,reg
import subprocess as sp,json,sys,os,time,random,resource
from pathlib import Path
root=d/'legacy'
revisions={'old':(root/'source.ok').read_text().strip(),'modern':base_sha}
bins={'old':root/'race','modern':d/'race'}
samples={'replication':(61129001,20),'replication2':(121280000,48)}
def read(p):return json.loads(p.read_bytes())
def store(p,v):write(p,json.dumps(v,indent=1)+'\n')
def lists():
 old,new=[read(d/'evidence/snapshots/science'/(lab+'.json'))for lab in ('pre','post')]
 lost=set(old['forced'])-set(new['forced'])
 subset=sorted(t for t in lost if t.startswith(('campus','research','science','launch')) or t in ('lane-space-race','chemistry-before-the-rocket') or 'pad'in t)
 assert len(lost)==203 and len(subset)==18
 assert set(subset)<=set(read(d/'flag-audit.json')['science']['base']['on'])
 return dict(before=old['forced'],after=new['forced'],add18=new['forced']+subset,ledger=[])
def plan(version,name,force,omit=()):
 p=root/'plans'/version/name
 p.mkdir(parents=True,exist_ok=True)
 binary=bins[version]
 cmd=[str(binary),'--victory','science','--label',name,'--strict-arm','--field','oldguard','--rival-space-floor','62','--rival-victory-pace','175']
 for opt,items in [('with',force),('without',sorted(omit))]:
  if items:
   fp=p/(opt+'.txt')
   write(fp,'\n'.join(items)+'\n')
   cmd+=['--'+opt,str(fp)]
 def probe(exe):
  return json.loads(sp.check_output([str(exe)]+cmd[1:]+['--arm'],stderr=sp.PIPE))
 a=probe(binary)
 assert not a['refused'],a['refused']
 if version=='old':
  b=probe(root/'names')
  assert b['manifest']==a
  a['active']=b['active']
 assert len(set(a['active']))==a['treatments']
 result=dict(commit=revisions[version],sha=digest(binary),cmd=cmd,arm=a)
 store(p/'arm.json',result)
 return result
def prepare():
 for name,force in lists().items():
  old=plan('old',name,force)['arm']
  want=set(old['active'])
  assert want<=set(reg), sorted(want-set(reg))
  assert old['treatments']==dict(before=738,after=544,add18=562,ledger=241)[name],(name,len(want))
  req=[t for t in force if t in want]
  extra=sorted(want-set(force)-defaults)
  new=plan('modern',name,extra+req,defaults-want)['arm']
  assert old['active']==new['active'] and old['hash']==new['hash']
  print(name,old['hash'],old['treatments'],len(extra),len(req))
 for name,orig in [('hostBefore','pre'),('hostAfter','post'),('deployed','base')]:
  p=d/'arms/science'/orig
  def loadfile(opt):
   return (p/(opt+'.txt')).read_text().split() if (p/(opt+'.txt')).exists() else []
  a=plan('modern',name,loadfile('with'),loadfile('without'))['arm']
  assert a['active']==read(p/'arm.json')['active']
  print(name,a['hash'],a['treatments'])
def specs(version,name):
 return read(root/'plans'/version/name/'arm.json')
def run(version,name,sample,first,n,jobs):
 spec=specs(version,name)
 cmd=spec['cmd']
 assert digest(Path(cmd[0]))==spec['sha']
 dest=root/sample/version
 dest.mkdir(parents=True,exist_ok=True)
 fn=dest/(name+'.jsonl')
 def done():
  seen=set()
  if fn.exists():
   for line in fn.open():
    r=json.loads(line); assert r['seed'] not in seen and r['commit']==spec['commit'] and r['arm']['hash']==spec['arm']['hash']
    field=r['field'];assert field['chairs']=='oldguard'and field['late_science'] is None and field['pace']==False and field['rung']is None and field['space_floor']==62 and field['victory_pace']==175
    seen.add(r['seed'])
  return seen
 want=set(range(first,first+n))
 missing=sorted(want-done())
 if not missing:return
 jp=root/'eighteen.jobs' if version=='modern'and (name=='without18'or(name=='deployed'and sample=='replication2')) else root/({'pinned':'six.jobs','saved':'saved.jobs'}.get(version,'jobs'))
 if name.startswith('subset18-'):jp=root/'subset.jobs'
 if jp.exists():jobs=int(jp.read_text().strip())
 assert 1<=jobs<=10
 args=cmd+['--out',str(fn),'--append','--seeds',','.join(map(str,missing)),'--jobs',str(jobs)]
 def cpu():
  r=resource.getrusage(resource.RUSAGE_CHILDREN)
  return r.ru_utime+r.ru_stime
 tic=time.monotonic();c=cpu()
 print(time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'launch',version,name,sample,missing[0],len(missing),jobs,flush=True)
 with fn.with_suffix('.log').open('ab')as f:
  sp.run(args,stdout=f,stderr=f,env=dict(os.environ,CIVVIS_COMMIT=spec['commit']),check=True)
 pc=cpu()-c
 with fn.with_suffix('.cpu').open('a') as f:
  print(json.dumps(dict(seeds=missing,jobs=jobs,seconds=pc,wall=time.monotonic()-tic)),file=f)
 assert want<=done()
 print('done',version,name,len(missing),round(time.monotonic()-tic,2),flush=True)
def scheduled(sample):
 jobs=[(v,n) for v in ('old','modern')for n in ('before','after','add18')]
 if sample=='replication':jobs.extend([('old','ledger'),('modern','hostBefore'),('modern','deployed')])
 return jobs
if __name__=='__main__':
 prepare()
 for sample in sys.argv[1:]:
  first,n=samples[sample]
  for k in range(0,n,12 if n==48 else 20):
   todo=scheduled(sample)
   if k:random.Random(first+k).shuffle(todo)
   for v,a in todo:
    run(v,a,sample,first+k,min(12 if n==48 else 20,n-k),3)
