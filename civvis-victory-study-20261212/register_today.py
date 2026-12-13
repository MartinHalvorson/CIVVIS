"""Confirm the November residual policies independently of the earlier build."""
import json,os,sys
from datetime import datetime,timezone
from pathlib import Path
from freshprepare import c,d,prepare,read,full
from reconfirm import resolution
bridge=d/'refresh'/(d/'fresh-id').read_text().strip()
spec=read(bridge/'registration.json')
assert spec['primary_source']==c.name and spec['primary_n']==2560 and spec['role']=='bridge'
dry='dry' in sys.argv[1:]
dest=c/'confirm'
info={}
extra={}
for lane, trial in spec['variants'].items():
 base=prepare(lane,dict(name='base'),not dry)
 changed=prepare(lane,trial,not dry)
 assert changed['enabled']==trial['add'] and changed['disabled']==trial['drop'],changed
 extra[lane]=current=resolution(lane,not dry)
 info[lane]=[base,changed,current]
 print(lane,'changed only',changed['enabled'],changed['disabled'],flush=True)
if dry:sys.exit(0)
when=datetime.now(timezone.utc).isoformat(timespec='seconds')
if (c/'registration.json').exists():when=read(c/'registration.json')['at']
primary={k:spec[k]for k in ['stage','first','block','variants','reason']}
primary.update(n=spec['primary_n'],source=c.name,role='primary',test=spec['primary_test'],at=when,
    choice_at=spec['at'],earlier_source=bridge.name,secondary_purpose=spec['secondary_purpose'],
    secondary={k:dict(name='resolved',add=f['enabled'],drop=f['disabled']) for k,f in extra.items()})
dest.mkdir(exist_ok=True)
for file,data in [(c/'registration.json',primary),(dest/'protocol.json',dict(design=primary,fields=info,sha256=full(c/'race'),probe_sha256=full(c/'flags')))]:
 if file.is_file():assert read(file)==data
 else:file.write_text(json.dumps(data,indent=1)+'\n')
print(c.name,when,primary['n'])
