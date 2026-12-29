from pairs import LAB,digest
from live_decisions import live_genes,orders_of,NO_BOARD
import json,gzip,sys,subprocess,tempfile,os
from pathlib import Path
def load(p):return json.loads(p.read_text())
root=LAB/'uu-host';study=root/sys.argv[1];bin=Path(sys.argv[2]).resolve()
for name in sys.argv[3:]:
 report=load(study/'report.json');q=next(x for x in report if name in x['game']);tag=q['game'];src=load(study/(tag+'-1.json'))
 assert src['source']['exe']==digest(bin)
 f=root/(tag+'.gz');assert digest(f)==src['source']['file'];explain=study/(tag+'-trace.json')
 out={};summary=[];index=0
 flags=[k for t in live_genes(src['source']['lane'])for k in ['--with',t]]
 with tempfile.TemporaryDirectory(dir=LAB)as tmp,tempfile.TemporaryFile('w+b') as log:
  cmd=[str(bin),'--mirror',tmp,'--serve','--fresh-board','--victory',src['source']['lane'],'--explain',*flags]
  with gzip.open(f)as stream,(Path(tmp)/'events.jsonl').open('wb')as events,subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=log,text=True)as h:
   for l in stream:
    events.write(l)
    if b'"kind":"state"'not in l and b'"kind": "state"'not in l:continue
    b=json.loads(l);t=b['turn'];frame=b.get('frame',0)
    if t>60:break
    events.flush();start=log.tell()
    h.stdin.write(f'{t}\n');h.stdin.flush();a=json.loads(h.stdout.readline());assert not (a.get('note')or'').startswith(NO_BOARD)
    end=log.tell();why=os.pread(log.fileno(),end-start,start).decode().splitlines();why=[k for k in why if k.startswith('[why]')];orders=orders_of(a)
    assert [t,frame,orders]==src['result']['decisions'][index];index+=1
    out[str(t)+'-'+str(frame)]=dict(orders=orders,why=why)
   h.stdin.close();assert h.wait(timeout=30)==0
 assert len(src['result']['decisions'])==index
 explain.write_text(json.dumps(out,indent=1)+'\n')
 print(name,index,sum(len(r['why'])for r in out.values()))
