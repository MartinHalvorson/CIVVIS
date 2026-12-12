"""Run controls on the registered reserve before choosing a challenger, without reporting outcomes."""
from fresh_run import d,sha,make,simulate,write,read
from datetime import datetime,timezone
import json,sys

def prepare(n,block):
 assert n%block==0 and n>=block>0
 assert (d/'ready').read_text().strip()==d.name
 assert not (d/'confirm/protocol.json').exists()
 controls={}
 for lane in ('science','culture'):
  obj=make(lane,'base')
  assert obj.hash==read(d/'flag-audit.json')[lane]['base']['hash']
  controls[lane]=obj.hash
 file=d/'blind-controls.json'
 now=datetime.now(timezone.utc).isoformat(timespec='seconds') if not file.exists() else read(file)['at']
 protocol=dict(at=now,stage='confirm',first=121300000,n=n,block=block,source=d.name,sha256=sha(),control=controls,
    scope="Unchanged deployed host plus lane on a recent main. Compute controls in advance. Use only completion counts and resource times before fixing challenger and sample size. Use all reserved maps in both comparisons.")
 write(file,json.dumps(protocol,indent=1)+'\n')
 print('blinded controls',n,'per lane',now)

def run(lane,jobs):
 spec=read(d/'blind-controls.json')
 assert spec['source']==d.name and spec['sha256']==sha() and spec['control'][lane]==make(lane,'base').hash
 for i in range(0,spec['n'],spec['block']):
  pace=d/('blind-'+lane+'.jobs')
  if pace.exists():jobs=int(pace.read_text().strip())
  simulate(lane,'base',spec['stage'],spec['first']+i,spec['block'],jobs)
 print(lane,'control reservation complete',spec['n'])

if __name__=='__main__':
 if sys.argv[1]=='register':prepare(int(sys.argv[2]),int(sys.argv[3]))
 else:run(sys.argv[1],int(sys.argv[2]))
