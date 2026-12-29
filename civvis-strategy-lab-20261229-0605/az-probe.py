from repairs_native import *
from live_decisions import live_genes
import tempfile,subprocess
p=l/'slot-boards/civvis-t12-20261224T195337Z/events.jsonl';s={}
selected={57:1376262,73:2097164,78:2228231,96:2621441,97:2621441}
with tempfile.TemporaryDirectory(dir=l) as td:
 q=Path(td);raw=bytearray()
 for r in p.open('rb'):
  raw.extend(r);b=json.loads(r);t=b.get('turn');k=b['kind']
  if t not in selected:continue
  uid=selected[t]
  if b.get('unit',b.get('subject'))==uid and k in ['host_move','order_verified','order_failed','order_refused']:print('actual',t,k,b.get('verb'),b.get('x'),b.get('y'),b.get('reason'))
  if b['kind']!='state' or b['frame']!=0:continue
  exe=l/'feud-pre/target/ci/civvis_orders'
  (q/'events.jsonl').write_bytes(raw)
  args=[str(exe),'--mirror',str(q),'--turn',str(t),'--victory','diplomatic','--explain']
  for flag in live_genes('diplomatic'):args+=['--with',flag]
  run=subprocess.run(args,text=True,capture_output=True,check=True)
  a=json.loads(run.stdout);(l/f'az-{t}.json').write_text(json.dumps(dict(**a,why=run.stderr.splitlines())))
  actions=[(h['verb'],h['x'],h['y']) for h in a['orders'] if h.get('subject')==uid];print('replay',t,actions)
  print([v[10:110] for v in run.stderr.splitlines() if 'Builder' in v and 'Expansion' in v][:3])
