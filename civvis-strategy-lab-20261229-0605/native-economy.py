"""Replay fixed host observations in a persistent process per arm. No command sent to the host."""
import json,gzip,subprocess,time,tempfile,resource,sys,os,collections as C,hashlib
from pathlib import Path
from live_decisions import live_genes,orders_of,NO_BOARD
from pairs import LAB,digest
exe=Path(os.getenv('LAB_BINARY',str(LAB/'civvis_orders.baseline')));baseline=live_genes('science');sha=digest(exe)
study=LAB/os.getenv('LAB_COHORT','native-screen');study.mkdir(exist_ok=True)
ref=set((LAB/'late-scout/genome_baseline.txt').read_text().split())
def run(k,tag,log):
 out=study/(k+'--'+tag+'.json')
 h=digest(log);active=baseline.copy()
 add=[];drop=[]
 for flag in tag.split('+'):
  if flag=='base':continue
  if flag in ref:
   if flag in active:
    active.remove(flag)
    if flag not in ("outgunned-seat-opens-armed","chop-feeds-the-long-build"):drop.append(flag)
   else:drop.append(flag)
  else:add.append(flag)
 args=[]
 for t in active+add:args+=['--with',t]
 for t in drop:args+=['--without',t]
 source=dict(archive=h,binary=sha,flags=args,game=k,arm=tag)
 if out.exists():
  z=json.load(out.open());assert z['source']==source;return z
 data={}; begin=time.monotonic()
 with tempfile.TemporaryDirectory(dir=LAB) as tmp,tempfile.TemporaryFile('w+') as logw:
  command=[str(exe),'--mirror',tmp,'--serve','--fresh-board','--victory','science','--explain',*args]
  with gzip.open(log,'rb') as full,(Path(tmp)/'events.jsonl').open('wb') as events,subprocess.Popen(command,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=logw,text=True) as p:
   for line in full:
    events.write(line)
    if b'"kind":"state"' not in line and b'"kind": "state"' not in line:continue
    v=json.loads(line);t=v['turn'];f=v.get('frame',0) or 0;events.flush();p.stdin.write(f'{t}\n');p.stdin.flush()
    reply=p.stdout.readline()
    if not reply:
     logw.seek(0);raise RuntimeError(logw.read()[:209])
    ans=json.loads(reply);assert not (ans.get('note') or '').startswith(NO_BOARD)
    idx=f'{t}/{f}/{len(data)}'
    data[idx]=orders_of(ans)
   p.stdin.close();p.wait(timeout=60);assert p.returncode==0
  logw.seek(0);logs=logw.read().splitlines();assert not any('panicked at' in v for v in logs)
  genes=[json.loads(v) for v in logs if v.startswith('{') and '"treatments"' in v];assert genes and all(s['treatments']==genes[0]['treatments'] for s in genes)
  why=[s for s in logs if s.startswith('[why]') if ('spy' in s.lower() and 'denial' in s.lower()) or 'first-pad' in s or 'chop-feeds-the-space' in s or 'revealed-launch' in s or 'serfdom' in s.lower() or 'builder window' in s.lower()]
  res=dict(source=source,genome=genes[0],treatments=genes[0]['treatments'],decisions=data,why=why,elapsed=time.monotonic()-begin)
  out.write_text(json.dumps(res)+'\n')
  return res
def minus(a,b):return list((C.Counter(tuple(x) for x in a)-C.Counter(tuple(x) for x in b)).elements())
def test(k,tag,log):
 base=run(k,'base',log);other=run(k,tag,log)
 delta=set(base['treatments'])^set(other['treatments'])
 assert delta==set(tag.split('+')),delta
 assert base['genome'].get('production_on')==other['genome'].get('production_on')
 a,b=base['decisions'],other['decisions'];assert list(a)==list(b)
 rows=[dict(frame=t,before=minus(a[t],b[t]),after=minus(b[t],a[t])) for t in a if a[t]!=b[t]]
 q=dict(tag=tag,run=k,frames=len(a),changes=len(rows),differences=rows)
 (study/(k+'--'+tag+'.diff')).write_text(json.dumps(q,indent=1)+'\n')
 print(k[-12:],tag,len(a),len(rows),rows[0]['frame'] if rows else 'none',len(other['why']),round(base['elapsed']+other['elapsed'],2),flush=True)
for file in sorted((LAB/'history-replay').glob('science--*.gz')):
 g=file.name.removeprefix('science--').removesuffix('.gz')
 if sys.argv[1]!='all' and sys.argv[1] not in g:continue
 for tag in sys.argv[2:]:test(g,tag,file)
