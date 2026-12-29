import collections as C,json,pathlib,sys,os,tempfile,hashlib,subprocess,time,statistics as st
from live_decisions import live_genes
lab=pathlib.Path(os.environ['LAB']);tags=live_genes('science')
def run(name,root,t):
 exe=(lab/name/'target/ci/civvis_orders').resolve()
 cmd=[str(exe),'--mirror',str(root),'--turn',str(t),'--victory','science','--explain']
 for k in tags:cmd+=['--with',k]
 start=time.monotonic();r=subprocess.run(cmd,text=True,capture_output=True,timeout=90,check=True)
 out=json.loads(r.stdout);g=json.loads(r.stderr.splitlines()[0])
 assert 'trade-growth-to-district' in g['treatments'] and out['orders']!=None
 return dict(arm=name,cmd=cmd,genome=g,output=out,elapsed=time.monotonic()-start)
def main():
 arm=sys.argv[1] if len(sys.argv)>1 else 'growth-study';label=sys.argv[2] if len(sys.argv)>2 else 'route-look'
 d=lab/label;d.mkdir(exist_ok=True);z=json.load((lab/'route-offers.json').open());idx=C.defaultdict(list)
 for r in z:
  if r['native']:idx[(r['tag'],r['t'],r['frame'])].append(r)
 n=0;changes=0;orders=0;times=[];all_prior=set()
 for tag in sorted(set(t for t,_,_ in idx)):
  with tempfile.TemporaryDirectory(dir=lab) as td:
   path=pathlib.Path(td);clean=path/'events.jsonl';raw=bytearray()
   for l in (lab/'replay'/tag/'events.jsonl').open('rb'):
    raw.extend(l)
    if b'"kind":"state"' not in l and b'"kind": "state"' not in l:continue
    b=json.loads(l);t=b.get('turn');frame=b.get('frame');key=(tag,t,frame)
    if key not in idx or b['kind']!='state':continue
    if t>125:break
    if key in all_prior:raise RuntimeError(key)
    all_prior.add(key)
    clean.write_bytes(raw)
    arms={};rec=dict(tag=tag,turn=t,frame=frame,inputs=idx[key],sha256=hashlib.sha256(raw).hexdigest(),bytes=len(raw))
    for source in (['feud-pre',arm] if n%2 else [arm,'feud-pre']):arms[source]=run(source,path,t)
    before,test=arms['feud-pre'],arms[arm]
    assert before['genome']==test['genome']
    times.append(test['elapsed']/before['elapsed'])
    left,right=(v['output']['orders'] for v in [before,test]);assert len(left)==len(right)
    diffs=[]
    for x,y in zip(left,right):
     if x==y:continue
     diffs.append([x,y]);assert x['verb']=='TRADE_ROUTE' and y['verb']=='TELEPORT_TO_CITY' and x['subject']==y['subject'],(key,diffs)
     assert any(c['x']==y['x'] and c['y']==y['y'] for c in b['cities'])
     assert any(q['origin_x']==y['x'] and q['origin_y']==y['y'] and q['yields']['food']>0 for q in b['route_options'])
    orders+=sum(x['verb']=='TRADE_ROUTE' for x in left)
    if diffs:
     print(tag,t,frame,len(diffs),[(x['subject'],(x['x'],x['y']),(y['x'],y['y'])) for x,y in diffs]);changes+=len(diffs)
    rec.update(arms=arms,diffs=diffs)
    (d/f'{n:03d}.json').write_text(json.dumps(rec))
    n+=1
 assert all_prior==set(idx)
 print('recordings',n,'source route starts',sum(map(len,idx.values())),'proposed',orders,'changed',changes,'median ratio',round(st.median(times),3))
if __name__=='__main__':main()
