from pathlib import Path
import os,json,gzip,subprocess,sys,tempfile,time,hashlib
from live_decisions import live_genes,orders_of
cases=json.load(open('cases.json'))
# Full IDs matter. Two games have the same HHMMSS.
root=Path.cwd()
def run(b,label,case,stop=999,explain=True,more=(),timed=False):
 tag=case['tag']
 folder=Path(label)
 folder.mkdir(exist_ok=True)
 target=folder/(tag+'.jsonl.gz')
 why=folder/(tag+'.log')
 flags=live_genes(case['lane'],root/'base'/'deploy')
 assert 'science-power-buys-fuel' in flags
 with tempfile.TemporaryDirectory()as scratch,why.open('wb')as journal:
  cmd=[str(root/b),'--mirror',scratch,'--serve','--fresh-board','--victory',case['lane']]
  if explain:cmd+=['--explain']
  for flag in flags:
   if flag not in more:cmd+=['--with',flag]
  cmd+=more
  if timed:cmd=['/usr/bin/time','-l']+cmd
  out=[];n=0
  (folder/(tag+'.notes')).unlink(missing_ok=True)
  with gzip.open(case['file'])as tape,(Path(scratch)/'events.jsonl').open('wb')as events,subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=journal)as child:
   for l in tape:
    isstate=b'"kind": "state"'in l or b'"kind":"state"'in l
    if isstate:
     state=json.loads(l);turn=state['turn']
     if state.get('terminal_snapshot') or turn>stop:break
    events.write(l)
    if not isstate:continue
    events.flush();child.stdin.write(f'{turn}\n'.encode());child.stdin.flush()
    line=child.stdout.readline()
    if not line:raise RuntimeError((tag,b,n,turn))
    reply=json.loads(line)
    if "science_power_fuel" in str(reply.get("note","")):
     note=str(reply['note']);ix=note.index('science_power_fuel')
     with (folder/(tag+'.notes')).open("a") as h:h.write(str((n,turn,state.get('frame',0),note[ix:ix+77]))+'\n')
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
def flags(label,q):
 return set(next(json.loads(s)for s in open(Path(label)/(q['tag']+'.log')) if s.startswith('{') and '"genome"'in s and json.loads(s).get('kind')=='genome')['treatments'])
def compare(q,b='candidate',explain=True):
 tag=q['tag']
 labels=['out-before','out-'+b]if explain else ['brief-before','brief-'+b]
 outputs=[]
 for exe,lab in zip(['before',b],labels):
  if (Path(lab)/(tag+'.jsonl.gz')).exists():m=load(lab,q)
  else:m=run(exe,lab,q,explain=explain)
  outputs.append(m)
 a,c=outputs
 assert len(a)==len(c)
 f=flags(labels[0],q)
 assert f==flags(labels[1],q) and 'science-power-buys-fuel'in f
 ds=[]
 for u,v in zip(a,c):
  assert u[:3]==v[:3]
  if u!=v:
   ds.append(dict(tag=tag,group=q['group'],idx=u[0],turn=u[1],frame=u[2],drop=[x for x in u[-1]if x not in v[-1]],add=[x for x in v[-1]if x not in u[-1]]))
 if not explain:
  assert a==load('out-before',q)and c==load('out-'+b,q)
 return len(a),len(f),ds
if __name__=='__main__':
 which=sys.argv[1]
 b=sys.argv[2] if len(sys.argv)>2 else 'candidate'
 selected=[q for q in cases if q['group']==which]
 focus=['042750Z','081546Z','232732Z','000413Z']
 selected.sort(key=lambda q:(not q['tag'].endswith(tuple(focus)),not q['tag'].endswith('042750Z'),q['turns']<140))
 frames=0;changes=[];rows=[]
 for i,q in enumerate(selected):
  count,nrules,d=compare(q,b)
  changes+=d;frames+=count
  rows.append(dict(tag=q['tag'],group=which,frames=count,genome=nrules,changed=len(d)))
  print(i,q['tag'],count,nrules,len(d),str(d)[:250]if d else '',flush=True)
  Path(which+'-'+b+'.json').write_text(json.dumps(dict(count=frames,rows=rows,changes=changes)))
 print(len(rows),frames,len(changes),len(set(z['tag']for z in changes)))
