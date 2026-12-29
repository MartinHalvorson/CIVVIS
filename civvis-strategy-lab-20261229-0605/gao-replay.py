from pathlib import Path
from live_decisions import live_genes,orders_of
from pairs import LAB,digest
import json,sys,os,subprocess,tempfile,gzip,collections as C
def read(p):return json.loads(p.read_text())
tag='civvis-t12-20261229T012213Z'
ref=LAB/'history-replay/guard-first'
control=read(ref/(tag+'-1.json'));baseline=control['game']['decisions']
g=read(next(ref.glob('*'+tag+'-trace1.json')))['genome']
file=LAB/'history-replay'/('science--'+tag+'.gz')
assert digest(file)==control['inputs']['sha256']
def run(exe,label,remove=None,aware=False):
 forces=control['inputs']['forces'];assert live_genes('science')==forces
 args=[]
 for t in forces:
  if remove!=t:args+=['--with',t]
 if remove and remove not in forces:args+=['--without',remove]
 env=dict(os.environ,TRACE_POST='1')
 if aware:env.update(GUARD_ANY='1')
 with tempfile.TemporaryDirectory(dir=LAB) as tmp:
  cmd=[str(exe),'--mirror',tmp,'--serve','--fresh-board','--victory','science','--explain',*args]
  path=Path(tmp)/'err';path.touch();seen=[];choices=[];changed=[];genome=None
  with gzip.open(file) as stream,(Path(tmp)/'events.jsonl').open('wb') as events,path.open('w') as log,path.open('r')as messages,subprocess.Popen(cmd,env=env,text=True,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=log)as proc:
   for raw in stream:
    events.write(raw)
    if b'"kind": "state"' not in raw and b'"kind":"state"' not in raw:continue
    state=json.loads(raw);turn=state['turn'];frame=state.get('frame')or 0
    if turn>70:break
    events.flush();proc.stdin.write(f'{turn}\n');proc.stdin.flush()
    ans=json.loads(proc.stdout.readline());text=messages.read().splitlines()
    if not genome:genome=next((json.loads(x)for x in text if x.startswith('{')and'"treatments"'in x),None)
    orders=orders_of(ans);index=len(seen);assert [turn,frame]==baseline[index][:2];seen.append([turn,frame,orders])
    if orders!=baseline[index][2]:changed.append(index)
    if turn==70:
     choices.append(dict(index=index,frame=frame,orders=[o for o in orders if o[2]=='1900550'],why=[s for s in text if s.startswith(('POST ','GUARD ','[why]'))]))
   proc.stdin.close();proc.wait(timeout=30);assert proc.returncode==0
  assert set(g['treatments'])^set(genome['treatments'])==({remove} if remove else set())
  if not remove and not aware:assert not changed,changed[:4]
  z=dict(digest=digest(exe),source=digest(file),seen=seen,choices=choices,changed=changed,genome=genome,removed=remove,aware=aware)
  (LAB/('gao-'+label+'.json')).write_text(json.dumps(z)+'\n')
  print(label,remove,len(changed),[v['orders']for v in choices if v['frame']==1],flush=True)
if sys.argv[1]=='knock':
 for name in [None,'faith-war-at-match-point-2','world-religion-condemns-the-faith-2','defend-force-holds-the-city-2']:
  run(Path('target/ci/civvis_orders').resolve(),'full-'+str(name),name)
else:
 p=LAB/'guard-trace/target/ci/civvis_orders'
 run(p,'trace')
 run(p,'aware',aware=True)
