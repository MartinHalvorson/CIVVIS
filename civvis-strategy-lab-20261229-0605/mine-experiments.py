from pathlib import Path
from live_decisions import live_genes,orders_of
import os,json,sys,tempfile,subprocess,collections as C,hashlib
l=Path(os.environ['LAB']);root=l/'mine-probe';dest=l/('mine-'+sys.argv[1]);dest.mkdir(exist_ok=True)
exe=Path(sys.argv[2]).resolve();h=hashlib.sha256(exe.read_bytes()).hexdigest();gras=live_genes('science')
changes=C.Counter();total=0;windows=json.load((root/'windows.json').open())
EUREKA='eureka-chasing-builder-2';OUTPUT='production-first'
assert EUREKA not in gras
for tag in sorted(set(f.rsplit('-',1)[0] for f in windows)):
 with tempfile.TemporaryDirectory(dir=l) as tmp:
  raw=bytearray();seen=set()
  for line in (l/'replay'/tag/'events.jsonl').open('rb'):
   raw.extend(line)
   if b'"kind": "state"' not in line and b'"kind":"state"' not in line: continue
   v=json.loads(line);t=v['turn']
   if t>70:break
   name=tag+f'-{t}.json'
   if name not in windows or t in seen:continue
   a=json.load((root/name).open());sha=hashlib.sha256(raw).hexdigest();assert a['sha']==sha
   seen.add(t);total+=1
   (Path(tmp)/'events.jsonl').write_bytes(raw)
   def play(case):
    cmd=[str(exe),'--mirror',tmp,'--turn',str(t),'--victory','science','--explain']
    env=dict(os.environ,TRACE_MINE="1")
    tags=gras+[EUREKA] if case in ['v2','crew'] else list(gras)
    for x in tags:
     if x==OUTPUT and case=='no-production':continue
     cmd+=['--with',x]
    if case=='no-production':cmd+=['--without',OUTPUT]
    if case in ['crew','ahead']:env['EXPERIMENT_MINE']=case
    f=subprocess.run(cmd,capture_output=True,text=True,check=True,timeout=60,env=env)
    o=json.loads(f.stdout);g=json.loads(f.stderr.splitlines()[0]);orders=orders_of(o)
    ids={str(b['id']) for b in a['builders']};moves=[k for k in orders if len(k)>2 and k[2] in ids and k[0]=='unit']
    return dict(builder=moves,orders=orders,genome=g,decision=o.get('decision'),trace=[line for line in f.stderr.splitlines() if line.startswith('JOBFIT')])
   out=dest/name
   if not out.exists():
    results={case:play(case) for case in sys.argv[3:]};out.write_text(json.dumps(dict(sha=sha,exe=h,results=results)))
   else:
    d=json.loads(out.read_text());assert d['exe']==h and d['sha']==sha;results=d['results']
   assert results['base']['orders']==a['orders'],name
   a0=set(results['base']['genome']['treatments'])
   for case,r in results.items():
    delta=set(r['genome']['treatments'])^a0
    assert delta==({'no-production':{OUTPUT},'crew':{EUREKA},'v2':{EUREKA}}.get(case,set())),(case,delta)
    if r['builder']!=results['base']['builder']:changes[case]+=1
print('verified',total,'of',len(windows),'changed builder orders',changes);assert total==len(windows)
