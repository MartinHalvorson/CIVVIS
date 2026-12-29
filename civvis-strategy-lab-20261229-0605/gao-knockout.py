from live_decisions import live_genes,orders_of
from pathlib import Path
import tempfile,subprocess,json,hashlib,os
l=Path(os.environ['LAB']);tag='civvis-t12-20261229T012213Z';case=json.load((l/'guard-base'/(tag+'-70-1.json')).open())
uid=1900550;exe=l/'slot-pre/target/ci/civvis_orders';args=[];genes=set(live_genes('science'));knocks=sorted(set('world-religion-condemns-the-faith-2 faith-war-needs-the-edge faith-war-before-the-flip-2 faith-war-at-match-point-2 faith-war-on-a-small-world war-kills-the-bands-2 board-ignores-the-faith-war war-raids-the-pads raid-pillage-prizes'.split())&set(case['genome']['treatments']))
raw=bytearray()
for line in (l/'replay'/tag/'events.jsonl').open('rb'):
 raw.extend(line)
 if b'"kind": "state"' not in line and b'"kind":"state"' not in line:continue
 b=json.loads(line)
 if b.get('turn')==70 and b['frame']==1:break
assert hashlib.sha256(raw).hexdigest()==case['sha']
saved=[]
with tempfile.TemporaryDirectory(dir=l) as td:
 (Path(td)/'events.jsonl').write_bytes(raw)
 for name in [None,*knocks]:
  cmd=[str(exe),'--mirror',td,'--turn','70','--victory','science','--explain']
  for flag in sorted(genes-{name}):cmd+=['--with' if name!=flag else '--without',flag]
  if name:
   z=subprocess.run(cmd+['--without',name],capture_output=True,text=True,timeout=30)
   if z.returncode:z=subprocess.run(cmd,capture_output=True,text=True,timeout=30)
  else:z=subprocess.run(cmd,capture_output=True,text=True,timeout=30)
  if z.returncode:print(name,z.returncode,z.stderr[:90]);continue
  result=json.loads(z.stdout);active=json.loads(z.stderr.splitlines()[0])
  if not name:assert result['orders']==case['response']['orders']
  delta=set(active['treatments'])^set(case['genome']['treatments'])
  sel=[r for r in result['orders'] if r.get('subject')==uid]
  same=(sel==[r for r in case['response']['orders'] if r.get('subject')==uid])
  why=[r for r in z.stderr.splitlines() if 'Hold at Gao' in r]
  saved.append(dict(tag=name,diff=sorted(delta),changed=not same,choice=sel,why=why))
  if not same or len(delta)>1:print(name,delta,sel,why[0][:110] if why else 'no hold')
(l/'gao-knockout5.json').write_text(json.dumps(saved,indent=1));print(len(saved),sum(r['changed'] for r in saved))
