from pathlib import Path
import os,json,gzip,subprocess,sys,tempfile,time,hashlib
from live_decisions import live_genes,orders_of
cases=json.load(open('cases.json'))
# Full IDs matter. Two games have the same HHMMSS.
cases.sort(key=lambda q:(not q['tag'].endswith(('045335Z','072744Z','232724Z','204824Z','050730Z')),q['label'] not in ('study','latest','later'),q['tag']))
root=Path.cwd()
def run(b,label,case,stop=99,explain=True,more=(),timed=False):
 tag=case['tag']
 folder=Path(label)
 folder.mkdir(exist_ok=True)
 target=folder/(tag+'.jsonl.gz')
 why=folder/(tag+'.log')
 flags=live_genes(case['lane'],root/'base'/'deploy')
 assert 'trader-fills-the-idle-route'in flags
 with tempfile.TemporaryDirectory()as scratch,why.open('wb')as journal:
  cmd=[str(root/b),'--mirror',scratch,'--serve','--fresh-board','--victory',case['lane']]
  if explain:cmd+=['--explain']
  for flag in flags:
   if flag not in more:cmd+=['--with',flag]
  cmd+=more
  if timed:cmd=['/usr/bin/time','-l']+cmd
  out=[];n=0
  with gzip.open(case['file'])as tape,(Path(scratch)/'events.jsonl').open('wb')as events,subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=journal)as child:
   for l in tape:
    isstate=b'"kind": "state"'in l or b'"kind":"state"'in l
    if isstate:
     state=json.loads(l);turn=state['turn']
     if turn>stop:break
    events.write(l)
    if not isstate:continue
    events.flush();child.stdin.write(f'{turn}\n'.encode());child.stdin.flush()
    line=child.stdout.readline()
    if not line:raise RuntimeError((tag,b,n,turn))
    reply=json.loads(line)
    orders=[o for o in reply['orders'] if not o['kind'].startswith(('order_','turn_verified'))]
    out.append([n,turn,state.get('frame',0),orders]);n+=1
   child.stdin.close()
  assert child.returncode==0 and n
  with gzip.open(target,'wt',compresslevel=1)as f:
   for r in out:f.write(json.dumps(r,separators=(',',':'))+'\n')
 return out
def load(label,q):
 return [json.loads(l)for l in gzip.open(Path(label)/(q['tag']+'.jsonl.gz'))]
def routes(rec):
 return [(z['subject'],z.get('x'),z.get('y')) for z in rec[-1] if z.get('verb')=='TRADE_ROUTE']
if __name__=='__main__':
 b,label=sys.argv[1:3]
 extra={'gold':['--without','early-route-feeds-production'],'food':['--without','trade-growth-to-district']}.get(label,[])
 selected=cases[:int(sys.argv[3])]if len(sys.argv)>3 else cases
 if label in ('gold','food'):
  selected=[q for q in cases if q['label']in ('study','latest','later')]
  assert len(selected)==43
 for i,q in enumerate(selected):
  if (Path(label)/(q['tag']+'.jsonl.gz')).exists():continue
  a=run(b,label,q,more=extra)
  print(i,q['tag'],len(a),sum(len(routes(r))for r in a),flush=True)
