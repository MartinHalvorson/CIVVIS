"""Check uncommitted dry work under an isolated temporary path. No outcomes or gameplay."""
import json,os,tempfile,shutil
from pathlib import Path
from types import SimpleNamespace
import freshprepare as p, fresh_run as r
d=p.d
prior=p.c
transfer=p.read(prior/'transfer/protocol.json')
flags=p.read(d/'flag-audit.json')
with tempfile.TemporaryDirectory(dir=d) as t:
 c=p.c=r.d=Path(t)/prior.name
 c.mkdir()
 for name in ['race','flags']:
  (c/name).symlink_to(prior/name)
 shutil.copytree(prior/'arms',c/'arms')
 (c/'transfer').mkdir()
 shutil.copy(prior/'transfer/protocol.json',c/'transfer/protocol.json')
 example=dict(source=c.name,n=96,first=121300000,stage='confirm',block=32,variants={},secondary={})
 for lane,arm in [('science','no_campus-claims-the-free-slot-2'),('culture','culture-cold-war-window')]:
  row=flags[lane][arm]
  example['variants'][lane]=dict(name=arm,add=sorted(row['plus']),drop=sorted(row['minus']))
  [example['secondary'][lane]]=[item for item in transfer['design']['variants'][lane] if item['name']=='resolved']
 f=c/'example.json'
 f.write_text(json.dumps(example))
 p.confirm(f,True)
 p.confirm(f,True)
 for lane in ['science','culture']:
  got=[]
  r.simulate=lambda l,name,stage,seed,*args: got.append((name,seed))
  r.run('confirm',lane,3)
  assert len(got)==len(set(got))==9
  assert [name for name,seed in got[3:6]]==list(reversed([name for name,seed in got[:3]]))
  print(lane,'block checks',len(got))
