from live_decisions import live_genes,orders_of
from live_status import tree_blobs
from pathlib import Path
import tempfile,subprocess,hashlib,os,sys,json,collections as C,io,gzip
l=Path(os.environ['LAB']); ref=(l/'start-revisions.txt').read_text().splitlines()[1]
exe=Path(sys.argv[2]).resolve(); ehash=hashlib.file_digest(exe.open('rb'),'sha256').hexdigest()
cases=[dict(x,pos=x['at'],guard={'id':x['uid']}) for p in (l/'post-upgrades').glob('*.json') for x in json.load(p.open())['posts'] if not x['reason']];output=l/sys.argv[1];output.mkdir(exist_ok=True)
wanted=C.defaultdict(list)
for c in cases:
 if len(sys.argv)>3 and c['name'] not in sys.argv[3:]:continue
 wanted[c['tag']].append(c)
def read(tag,lines):
 sets=wanted[tag];turns=set(c['turn'] for c in sets);payload=bytearray();lane=sets[0]['lane'];args=[]
 for flag in live_genes(lane):args+=['--with',flag]
 hist=[];seen=set()
 with tempfile.TemporaryDirectory(dir=l) as tmp:
  for line in lines:
   payload.extend(line)
   if b'"kind": "state"' not in line and b'"kind":"state"' not in line:
    if b'"order_verified"' in line or b'"host_move"' in line:
     e=json.loads(line)
     if e['turn'] in turns and any(c['guard']['id'] in [e.get('subject'),e.get('unit')] for c in sets):hist.append(e)
    continue
   a=json.loads(line);t=a['turn']
   if t>max(turns)+1:break
   if t not in turns or a.get('terminal_snapshot') or t in seen:continue
   seen.add(t)
   active=[]
   for c in sets:
    if t!=c['turn']:continue
    uid=c['guard']['id'];unit=next((u for u in a['units'] if u['id']==uid),None)
    if unit and [unit['x'],unit['y']]==c['pos']:
     card=next(v for v in a['cities'] if [v['x'],v['y']]==c['at'])
     assert unit['upgrade_to']==c['to'] and not unit.get('upgrade_blocked_reason')
     active.append(dict(c,city_hp=card['max_damage']-card['damage'],net=a.get('gold_per_turn'),upkeep=a.get('unit_maintenance_total'),unit=unit))
   if not active:continue
   out=output/(tag+'-'+str(t)+'-'+str(a['frame'])+'.json');sha=hashlib.sha256(payload).hexdigest()
   if not out.exists():
    (Path(tmp)/'events.jsonl').write_bytes(payload)
    proc=subprocess.run([str(exe),'--mirror',tmp,'--turn',str(t),'--victory',lane,'--explain',*args],text=True,capture_output=True,check=True,timeout=60)
    res=json.loads(proc.stdout);g=json.loads(proc.stderr.splitlines()[0])
    assert res['turn']==t
    obj=dict(cases=active,frame=a['frame'],exe=ehash,sha=sha,genome=g,response=res,orders=orders_of(res),why=proc.stderr.splitlines()[1:])
    out.write_text(json.dumps(obj,indent=1))
   else:obj=json.loads(out.read_text());assert obj['sha']==sha and ehash==obj['exe']
   for c in active:
    uid=c['guard']['id'];moves=[(r[1],r[3],r[4]) for r in obj['orders'] if len(r)>4 and r[0]=='unit' and r[2]==str(uid)]
    print(c['name'],t,a['frame'],uid,moves,'verified',c['verified'])
 (output/(tag+'-receipts.json')).write_text(json.dumps(hist,indent=1))
needed=[]
for g in wanted:
 p=next((p for d in ['replay','slot-boards','archer-boards','guard-boards'] if (p:=l/d/g/'events.jsonl').exists()),None)
 if not p:needed.append('runs/'+g+'/events.jsonl.gz')
 else:
  with p.open('rb') as f:read(g,f)
if needed:
 for p,b in tree_blobs(Path.cwd(),ref,needed):
  tag=p.split('/')[1]
  with gzip.GzipFile(fileobj=io.BytesIO(b)) as f:read(tag,f)
