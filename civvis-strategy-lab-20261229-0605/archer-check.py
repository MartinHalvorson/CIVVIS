"""Replay each candidate first decision, plus the frame after Iron Working."""
from pathlib import Path
import os,json,subprocess,tempfile,sys,hashlib,collections as C
from live_decisions import live_genes
l=Path(os.environ['LAB']);cases=json.load(open(l/'archer-opportunities.json'));cases={(v['tag'],v['t'],v['frame']):v for v in cases}
out=l/sys.argv[1];out.mkdir(exist_ok=True);binary=sys.argv[2];results=[]
for tag in sorted(set(k[0] for k in cases)):
 c=[r for k,r in cases.items() if k[0]==tag];lane=c[0]['lane'];active=live_genes(lane)
 with tempfile.TemporaryDirectory(dir=l) as td:
  p=Path(td);raw=bytearray();control=False
  for line in (l/'archer-boards'/tag/'events.jsonl').open('rb'):
   raw.extend(line)
   if b'"kind": "state"' not in line and b'"kind":"state"' not in line:continue
   b=json.loads(line);t=b['turn'];k=(tag,t,b.get('frame'))
   e=cases.get(k)
   if not e and b['frame']==0 and 'TECH_IRON_WORKING' in b['techs'] and 'TECH_MACHINERY' not in b['techs'] and not b.get('research') and 'TECH_ENGINEERING' in b['techs']:
    e=dict(t=t,tag=tag,lane=lane,frame=b['frame'],current=None,control=True);control=True
   if not e:continue
   (p/'events.jsonl').write_bytes(raw)
   cmd=[str(binary),'--mirror',str(p),'--turn',str(t),'--victory',lane,'--explain']
   for flag in active:cmd+=['--with',flag]
   z=subprocess.run(cmd,text=True,capture_output=True,timeout=60,check=True);a=json.loads(z.stdout);assert a['turn']==t
   why=[k for k in z.stderr.splitlines() if 'Research/Decision' in k]
   orders=[k.get('verb') for k in a['orders'] if k.get('kind')=='research']
   row=dict(**e,sha256=hashlib.sha256(raw).hexdigest(),why=why,order=orders,archer_goal=any('standing Archer' in x for x in why))
   results.append(row)
   (out/f'{tag}-{t}.json').write_text(json.dumps(dict(summary=row,reply=a,genome=json.loads(z.stderr.splitlines()[0]),why=z.stderr.splitlines()[1:])))
   if control:break
(out/'summary.json').write_text(json.dumps(results,indent=1)+'\n')
print('prefixes',len(results),'candidate',sum(not r.get('control') for r in results),'acting on shortcut',sum(r['archer_goal'] and not r.get('control') for r in results))
for r in results:
 if not r.get('current') and not r.get('control'):print(r['tag'][-12:],r['t'],r['lane'],r['n'],int(r['appr']),r['archer_goal'],r['order'],str(r['why'])[:104])
