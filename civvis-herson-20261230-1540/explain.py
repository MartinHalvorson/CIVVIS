import json,sys,subprocess,tempfile,gzip,os,hashlib
from live_decisions import live_genes
from pathlib import Path
def replay(binary,label,case,stop,extra=[],why=True):
 name=case['tag'].split("T")[-1][:6]
 base=Path(label);base.mkdir(exist_ok=True)
 with tempfile.TemporaryDirectory()as folder,open(base/(name+'.log'),'w')as whyfile,gzip.open(base/(name+'.jsonl.gz'),'wt',compresslevel=2)as dest:
  command=[str(binary),'--mirror',folder,'--serve','--fresh-board','--victory',case['lane']]
  if why:command.append('--explain')
  for tag in live_genes(case['lane']):command.extend(['--with',tag])
  command+=extra
  with gzip.open(case['file'],'rb')as history,(Path(folder)/'events.jsonl').open('wb')as events,subprocess.Popen(command,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=whyfile) as child:
   for row in history:
    events.write(row)
    if b'"kind": "state"' not in row and b'"kind":"state"' not in row:continue
    x=json.loads(row);t=x['turn']
    if t>stop:break
    events.flush();child.stdin.write(('%s\n'%t).encode());child.stdin.flush();line=child.stdout.readline()
    if not line:raise RuntimeError((t,name))
    y=json.loads(line)
    dest.write(json.dumps([t,x.get('frame',0),[[o.get(k)for k in ('kind','subject','verb','x','y')] for o in y['orders']]])+'\n')
   child.stdin.close()
  assert child.returncode==0
  print(name,t,flush=True)
cases=json.load(open('cases.json'));cases['150352Z']=dict(label='nubia',file='nubia.gz',lane='religious',tag='civvis-t12-20261230T150352Z')
if __name__=='__main__':
 for name in sys.argv[1:]:
  r=next(q for tag,q in cases.items() if tag.endswith(name+"Z"))
  replay(os.getenv("BIN","./decider"),os.getenv("OUT","journal"),r,int(os.getenv("UNTIL","105")),os.getenv("EXTRA","").split())
