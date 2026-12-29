from pathlib import Path
import json,os,subprocess,tempfile,sys,hashlib,collections as C
from live_decisions import live_genes
from repairs_native import dis,xy
l=Path(os.environ['LAB']);allcases=json.load((l/'cycles.json').open());name=sys.argv[1] if len(sys.argv)>1 else 'cycles-before'
exe=Path(sys.argv[2]) if len(sys.argv)>2 else l/'feud-pre/target/ci/civvis_orders'
d=l/name;d.mkdir(exist_ok=True)
tags=live_genes('science')
replay=[];game_tags=sorted(set(k['tag'] for k in allcases))
with tempfile.TemporaryDirectory(dir=l) as dirname:
 root=Path(dirname)
 for tag in game_tags:
  inputs=[k for k in allcases if k['tag']==tag];raw=bytearray();turns=set()
  for line in (l/'replay'/tag/'events.jsonl').open('rb'):
   raw.extend(line)
   if b'"kind":"state"' not in line and b'"kind": "state"' not in line:continue
   b=json.loads(line);t=b['turn']
   if t in turns:continue
   turns.add(t)
   q=[e for e in inputs if e['start']<=t<=e['end']]
   if not q:continue
   (root/'events.jsonl').write_bytes(raw)
   cmd=[str(exe),'--mirror',str(root),'--turn',str(t),'--victory','science']
   for gene in tags:cmd+=['--with',gene]
   res=subprocess.run(cmd+['--explain'],capture_output=True,text=True,check=True,timeout=60);g=json.loads(res.stderr.splitlines()[0])
   orders=json.loads(res.stdout)
   diagnostics=json.loads(subprocess.run(cmd+['--explain-builders','--builder-strategy','science'],capture_output=True,text=True,check=True,timeout=60).stdout)
   assert diagnostics['turn']==t
   info=dict(sha256=hashlib.sha256(raw).hexdigest(),genome=g,orders=orders,builders=diagnostics,why=res.stderr.splitlines()[1:])
   output=d/f'{tag}-{t}.json';output.write_text(json.dumps(info))
   for row in q:
    uid=row['uid'];native=orders['decision']['unit_ids'].get(str(uid));v=next(u for u in b['units'] if uid==u['id'])
    job=next((k for k in diagnostics['builders'] if k['native_builder']==uid),None)
    o=[w for w in orders['orders'] if w.get('subject')==uid and w.get('kind')=='unit']
    act=[z for z in orders['decision']['native_actions'] if z.get('unit')==native]
    expected=row['a'] if (t-row['start'])%2 else row['b']
    matches=any(h['verb']=='MOVE_TO' and [h['x'],h['y']]==expected for h in o)
    enemies=[(e.get('kind'),xy(e),dis(xy(v),xy(e),74)) for e in b['hostiles'] if 'x' in e and 'y' in e]
    near=min([a[2] for a in enemies],default=100)
    replay.append(dict(record=output.name,tag=tag,t=t,frame=b.get('frame'),uid=uid,position=xy(v),native=native,expected=expected,matches=matches,last=t==row['end'],nearest=near,orders=o,actions=act,job=job))
    print(tag[-10:],t,uid,native,xy(v),'saw',near,'expected',expected,'proposed',[(k['verb'],k['x'],k['y']) for k in o],matches)
(d/'summary.json').write_text(json.dumps(replay,indent=1)+'\n')
a=[r for r in replay if not r['last']]
print(len(replay),'first frames',len(a),'turns before end',sum(r['matches'] for r in a),'same target on fresh replay',sum(r['nearest']<=3 for r in a),'enemy near')
