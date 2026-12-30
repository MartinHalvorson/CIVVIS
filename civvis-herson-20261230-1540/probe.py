import gzip,json,sys,shutil,subprocess
from pathlib import Path
from live_decisions import live_genes
a=json.load(open('cases.json'));q=next(q for t,q in a.items() if t.endswith(sys.argv[1]+'Z'));t=int(sys.argv[2]);p=Path('probe');p.mkdir(exist_ok=True)
with gzip.open(q['file'])as f,(p/'events.jsonl').open('wb')as to:
 for l in f:
  to.write(l)
  if b'"kind": "state"' in l and json.loads(l)['turn']==t:break
cmd=['./decider','--turn',str(t),'--mirror','probe','--victory',q['lane']]+[a for g in live_genes(q['lane'])for a in ['--with',g]]
for suffix in ['--explain-settler','--dump-mirror','']:
 fp=p/(sys.argv[1]+'-'+str(t)+suffix+'.txt')
 with fp.open('w')as f:
  r=subprocess.run(cmd+([suffix] if suffix else []),stdout=f,stderr=subprocess.PIPE,text=True)
 print(fp,r.returncode,r.stderr[-141:])
