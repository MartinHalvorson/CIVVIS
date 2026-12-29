"""Copy ledger evidence, with exact first observation of each targeted turn."""
from pathlib import Path
import os,sys,json,gzip,hashlib
from live_status import tree_blobs
lab=Path(os.environ['LAB']); ref=(lab/'start-revisions.txt').read_text().splitlines()[1]
records=[x for x in json.loads((lab/'findings.json').read_text()) if x['lane']=='science']
def paths():
 for d in records:yield 'runs/'+d['game']+'/events.jsonl.gz'
table={v['game']:v for v in records}; meta=[]
for name,blob in tree_blobs(Path.cwd(),ref,list(paths())):
 tag=name.split('/')[1]; d=table[tag]; k=d['defensive']
 root=lab/'replay'/tag;root.mkdir(exist_ok=True,parents=True)
 whole=gzip.decompress(blob);(root/'events.jsonl').write_bytes(whole)
 tdir=lab/'queries'/tag;tdir.mkdir(exist_ok=True,parents=True)
 for t in [k, d['political'], d['feudal']]:
  if not t:continue
  offset=0;target=tdir/f't{t}';target.mkdir(exist_ok=True)
  for l in whole.splitlines(keepends=True):
   offset+=len(l)
   if b'"kind": "state"' not in l and b'"kind":"state"' not in l:continue
   state=json.loads(l)
   if state.get('kind')=='state' and state['turn']==t and not state.get('terminal_snapshot'):
    raw=whole[:offset];(target/'events.jsonl').write_bytes(raw)
    meta.append(dict(tag=tag,turn=t,frame=state.get('frame'),purpose='civic' if t==k else 'opening' if t==d['political'] else 'builder',observed=None if not state.get('civic_tree') else any(r.get('can_progress') and r['t']=='CIVIC_FEUDALISM' for r in state.get('civic_tree',[])),bytes=offset,sha256=hashlib.sha256(raw).hexdigest()))
    break
 print(tag,d['civ'],len(whole),k,d['feudal'])
(lab/'queries'/'cases.json').write_text(json.dumps(meta,indent=1))
