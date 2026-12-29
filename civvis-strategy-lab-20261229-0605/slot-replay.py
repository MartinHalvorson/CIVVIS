"""Read same host-visible prefix in both arms. Compare proposed orders only."""
from live_decisions import live_genes,orders_of
from collections import defaultdict,Counter
from pathlib import Path
import tempfile,time,resource,hashlib,subprocess,json,sys,os,statistics as st
l=Path(os.environ['LAB']);dest=l/sys.argv[1];dest.mkdir(exist_ok=True);roots=[Path(x).resolve() for x in sys.argv[2:4]]
assert len(roots)==2
def cpu():
 u=resource.getrusage(resource.RUSAGE_CHILDREN);return u.ru_utime+u.ru_stime
def run(arm,root,board,t,lane):
 exe=root/'target/ci/civvis_orders'
 command=[str(exe),'--mirror',str(board),'--turn',str(t),'--victory',lane,'--explain']
 for k in live_genes(lane):command+=['--with',k]
 a=cpu();wt=time.monotonic()
 r=subprocess.run(command,text=True,capture_output=True,timeout=120,check=True)
 elapsed=time.monotonic()-wt;c=cpu()-a
 out=json.loads(r.stdout);g=json.loads(r.stderr.splitlines()[0])
 assert 'trade-growth-to-district' in g['treatments'] and out.get('orders') is not None
 return dict(genome=g,orders=orders_of(out),raw=out,cpu=c,elapsed=elapsed)
def diff(left,right):return [list(t) for t in (Counter(map(tuple,left))-Counter(map(tuple,right))).elements()]
def probe():
 idx=defaultdict(list)
 for f in ['route-offers-exact','slot-quotes']:
  for r in json.load((l/(f+'.json')).open()):
   if r['native']:idx[(r['tag'],r['t'],r['frame'],r.get('lane','science'))].append(r)
 after={};summaries=[];seen=set();allcases=set()
 for g in sorted(set(i[0] for i in idx)):
  with tempfile.TemporaryDirectory(dir=l) as td:
   p=Path(td);r=(l/'slot-boards'/g/'events.jsonl')
   if not r.exists():r=l/'replay'/g/'events.jsonl'
   target=max(k[1] for k in idx if k[0]==g)
   raw=bytearray()
   for line in r.open('rb'):
    raw.extend(line)
    if b'"kind":"state"' not in line and b'"kind": "state"' not in line:continue
    v=json.loads(line)
    if v.get('kind')!='state':continue
    t=v['turn']
    if t>target:break
    chosen=next((k for k in idx if k[:3]==(g,t,v.get('frame'))),None)
    if not chosen:continue
    assert chosen not in seen;seen.add(chosen)
    tag,t,frame,lane=chosen;inputs=idx[chosen]
    (p/'events.jsonl').write_bytes(raw)
    n=len(summaries)
    out=dest/f'{n:03d}.json';digest=hashlib.sha256(raw).hexdigest()
    if not out.exists():
     arms={arm:run(arm,roots[arm],p,t,lane) for arm in ([1,0] if n%2 else [0,1])}
     a=arms[0];b=arms[1]
     assert a['genome']==b['genome']
     before=diff(a['orders'],b['orders']);after=diff(b['orders'],a['orders'])
     direct=set(x['unit'] for x in inputs if x.get('kind') in ['over','placed'])
     starts=set(x['unit'] for x in inputs)
     for x in starts:allcases.add((tag,t,frame,x))
     summary=dict(tag=tag,turn=t,frame=frame,lane=lane,sha256=digest,bytes=len(raw),starts=len(starts),targeted=len(direct),routes=sum(o[1]=='TRADE_ROUTE' for o in a['orders']),old=before,new=after,elapsed=[a['elapsed'],b['elapsed']],cpu=[a['cpu'],b['cpu']])
     out.write_text(json.dumps(dict(summary=summary,inputs=inputs,arms=[a,b])))
    else:
     summary=json.loads(out.read_text())['summary'];assert digest==summary['sha256']
    if summary['old'] or summary['new']:print(tag,t,frame,lane,summary['old'],summary['new'])
    summaries.append(summary)
 assert set(idx)==seen
 (dest/'summary.json').write_text(json.dumps(summaries,indent=1)+'\n')
 print('prefixes',len(summaries),'starts',sum(x['starts'] for x in summaries),'targeted',sum(x['targeted'] for x in summaries),'orders',sum(x['routes'] for x in summaries),'any change',sum(bool(x['old'] or x['new']) for x in summaries))
 for k in ['cpu','elapsed']:
  print(k,'median (ms)',*[round(1000*st.median(x[k][i] for x in summaries),2) for i in range(2)])
probe()
