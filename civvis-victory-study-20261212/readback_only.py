from freshprepare import c,d,out,read,dump_json,prepare,full
from reconfirm import resolution
import sys,shutil
validate='dry'not in sys.argv
record=read(out/'paired/confirm/protocol.json')['design']
summary=dict(source=c.name,primary=record['source'],probe=full(c/'flags'),versions={})
for lane,trial in record['variants'].items():
 base=prepare(lane,{'name':'base'},validate)
 changed=prepare(lane,trial,validate)
 assert changed['enabled']==trial['add']and changed['disabled']==trial['drop']
 resolved=resolution(lane,validate)
 summary['versions'][lane]=[base,changed,resolved]
 print(lane,len(resolved['enabled']),len(resolved['disabled']),changed['enabled'],changed['disabled'])
 if validate:
  origin=c/'arms'/lane/trial['name']
  dest=out/'arms'/c.name/lane/trial['name'];dest.mkdir(exist_ok=True,parents=True)
  for f in origin.iterdir():shutil.copyfile(f,dest/f.name)
if validate:
 summary['runner']=full(c/'race')
 dump_json(out/'readback.json',summary)
