"""Repeat the choices on overlapping maps on the stock-mode revision."""
from datetime import datetime,timezone
import sys
from freshprepare import c,d,prepare,read,full,dump_json
from reconfirm import resolution
spec=read(c/'intent.json')
assert spec['role']=='stock' and spec['source']==c.name
dry='dry'in sys.argv[1:]
dest=c/'stock'
info={}
extra={}
for lane,trial in spec['variants'].items():
 base=prepare(lane,dict(name='base'),not dry)
 changed=prepare(lane,trial,not dry)
 assert changed['enabled']==trial['add'] and changed['disabled']==trial['drop'],changed
 extra[lane]=current=resolution(lane,not dry)
 info[lane]=[base,changed,current]
 print(lane,'changed only',changed['enabled'],changed['disabled'],flush=True)
if dry:sys.exit(0)
now=datetime.now(timezone.utc).isoformat(timespec='seconds')
if (c/'registration.json').is_file(): now=read(c/'registration.json')['at']
spec.update(at=now,secondary={k:dict(name='resolved',add=f['enabled'],drop=f['disabled']) for k,f in extra.items()})
dest.mkdir(exist_ok=True)
for file,data in [(c/'registration.json',spec),(dest/'protocol.json',dict(design=spec,fields=info,sha256=full(c/'race'),probe_sha256=full(c/'flags')))]:
 if file.is_file():assert read(file)==data
 else:dump_json(file,data)
print(c.name,now,spec['n'])
