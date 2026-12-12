from fresh_run import d as c, make,read,write,simulate,sha,full
from datetime import datetime,timezone
from pathlib import Path
import json,os,random,sys
d=Path(os.environ['D'])
exe=d/'removed/race'
arms={'science':['suzerain-cards','research-grants-first'],'culture':['suzerain-cards','culture-coverage']}
protocol=c/'removed/protocol.json'

def register():
 source=read(c/'transfer/protocol.json')
 assert source['design']['source']==c.name and source['sha256']==sha()
 n=source['design']['n']
 for lane,labels in arms.items():
  base=make(lane,'base')
  for label in labels:
   folder=c/'arms'/lane/label
   folder.mkdir(exist_ok=True)
   for item in (folder.parent/'base').glob('*.txt'):
    write(folder/item.name,item.read_text())
   write(folder/'arm.json',json.dumps(dict(base.arm,label=label),indent=1)+'\n')
   assert make(lane,label).hash==base.hash
 t=read(protocol)['at'] if protocol.exists()else datetime.now(timezone.utc).isoformat(timespec='seconds')
 info=dict(stage='removed',source=c.name,control_sha256=sha(),sha256=full(exe),patch_sha256=full(d/'evidence/removed-probe.diff'),
           first=source['design']['first'],n=n,block=16,check=16,policies=arms,at=t,
           reason='Recovery of three actual August code deletions on the transfer maps. Compare each rule separately with its unmodified transfer control. Verify the first 16 controls against the instrumented build. Exploratory only.')
 protocol.parent.mkdir(exist_ok=True)
 write(protocol,json.dumps(info,indent=1)+'\n')
 print(t,arms,flush=True)
def run(lane,jobs):
 info=read(protocol)
 assert info['source']==c.name and info['control_sha256']==sha() and info['sha256']==full(exe) and info['policies']==arms
 for i in range(0,info['n'],info['block']):
  seq=arms[lane].copy()
  random.Random(12161500+i).shuffle(seq)
  if i==0:seq.insert(0,'base')
  for name in seq:
   adjust=c/('removed-'+lane+'.jobs')
   if adjust.exists():jobs=int(adjust.read_text().strip())
   simulate(lane,name,'removed',info['first']+i,info['block'],jobs,rule_binary=exe)
if sys.argv[1]=='register':register()
else:run(sys.argv[1],int(sys.argv[2]))
