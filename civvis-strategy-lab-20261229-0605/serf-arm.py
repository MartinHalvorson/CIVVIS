from live_decisions import live_genes,orders_of
from live_status import tree_blobs
from pathlib import Path
from pairs import LAB as l,digest
import tempfile,subprocess,hashlib,os,sys,json,collections as C,io,gzip
ref=(l/'start-revisions.txt').read_text().splitlines()[1]
exe=Path(sys.argv[2]).resolve(); ehash=digest(exe)
output=l/sys.argv[1];output.mkdir(exist_ok=True)
wanted=C.defaultdict(list)
for c in json.load((l/'serf-audit.json').open())['openings']:
 if not (c['in_era'] and c['menu'] and not c['settling']):continue
 if len(sys.argv)>3 and c['lane'] not in sys.argv[3:]:continue
 wanted[c['tag']].append(c)
def read(tag,lines):
 sets=wanted[tag];turns=set(c['t']-1 for c in sets);payload=bytearray();lane=sets[0]['lane'];args=[]
 for flag in live_genes(lane):args+=['--with',flag]
 if os.getenv("SERF_ADD"):args+=["--with","builder-charge-window"]
 with tempfile.TemporaryDirectory(dir=l) as tmp:
  for line in lines:
   payload.extend(line)
   if b'"kind": "state"' not in line and b'"kind":"state"' not in line:continue
   a=json.loads(line);t=a['turn']
   if t>max(turns):break
   if t not in turns or a.get('terminal_snapshot'):continue
   active=[dict(c,cid=z['id']) for c in sets if t==c['t']-1 for z in a['cities'] if z['name']==c['city']]
   if not active:continue
   out=output/(tag+'-'+str(t)+'-'+str(a['frame'])+'.json');sha=hashlib.sha256(payload).hexdigest()
   if not out.exists():
    (Path(tmp)/'events.jsonl').write_bytes(payload)
    proc=subprocess.run([str(exe),'--mirror',tmp,'--turn',str(t),'--victory',lane,'--explain',*args],text=True,capture_output=True,check=True,timeout=60)
    res=json.loads(proc.stdout);g=json.loads(proc.stderr.splitlines()[0]);assert res['turn']==t
    obj=dict(cases=active,turn=t,frame=a['frame'],exe=ehash,sha=sha,genome=g,response=res,orders=orders_of(res),why=proc.stderr.splitlines()[1:],policies=a['policies'],government=a['government'],change=a['policy_change'])
    out.write_text(json.dumps(obj,indent=1))
   else:obj=json.loads(out.read_text());assert obj['sha']==sha and ehash==obj['exe']
   items=' '.join(o[1]for o in obj['orders']if o[0]=='produce' and any(o[2]==str(c['cid']) for c in active))
   policy=' '.join(str(o[:3]) for o in obj['orders'] if 'policy' in o[0])
   if a['frame']==0:print(tag[-12:],t,lane,active[0]['policy_after'],items,policy[:135])
needed=[]
for g in wanted:
 p=next((l/'history-replay').glob('*--'+g+'.gz'),None)
 if p:
  with gzip.open(p) as f:read(g,f)
 else:needed.append('runs/'+g+'/events.jsonl.gz')
if needed:
 for p,b in tree_blobs(Path.cwd(),ref,needed):
  tag=p.split('/')[1]
  with gzip.GzipFile(fileobj=io.BytesIO(b)) as f:read(tag,f)
