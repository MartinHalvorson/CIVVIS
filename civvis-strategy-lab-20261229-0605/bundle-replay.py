"""Replay a recording frame by frame through the app's streaming decider. The host log stays fixed in both arms even if an order differs."""
from pathlib import Path
import os,json,hashlib,sys,time,resource,collections as C
from live_decisions import live_genes,replay
from live_status import tree_blobs
from pairs import LAB,digest
def read(p):return json.loads(p.read_text())
tag=sys.argv[1]; book=LAB/'history-replay';book.mkdir(exist_ok=True);root=book/tag;root.mkdir(exist_ok=True)
ref=(LAB/'start-revisions.txt').read_text().splitlines()[1]
lanes={v['game']['row']['tag']:v['game']['row']['target'] for v in read(LAB/'cohort.json')}
if tag=='slot':cases=set(s['tag'] for s in read(LAB/'slot-frozen-probe/choices.json'))
elif tag=='mach':cases=set(s['tag'] for s in read(LAB/'archer-compare.json')['orders'])
elif tag=='guard':cases=set(s['tag'] for s in read(LAB/'guard-shortlist.json'))
elif tag=='repair':cases=set(k for k,v in lanes.items() if v=='science')
elif tag=='bundle':
 extra=read(LAB/'plots-logs/cases.json');cases=set(extra);lanes={k:q['lane']for k,q in extra.items()}
elif tag=='wall':
 cases={p.stem for p in (LAB/'stack-survey').glob('*.json')}; assert len(cases)==40 and cases<=lanes.keys()
else:raise ValueError(tag)
if os.environ.get('REPLAY_ONE'):cases=set(k for k in cases if os.environ['REPLAY_ONE'] in k)
def path(k):return (LAB/'plots-logs')/(lanes[k]+'--'+k+'.gz')
missing=['runs/'+k+'/events.jsonl.gz' for k in sorted(cases) if not path(k).exists()]
if missing:
 for name,b in tree_blobs(Path.cwd(),ref,missing):
  p=path(name.split('/')[1]);p.write_bytes(b)
assert cases and all(path(k).is_file() for k in cases)
if len(sys.argv)==2:
 print(len(cases),'games staged');sys.exit(0)
def cpu():
 u=resource.getrusage(resource.RUSAGE_CHILDREN);return u.ru_utime+u.ru_stime
bins=list(map(Path,sys.argv[2:])); assert len(bins)==2
def minus(x,y):return [list(k) for k in (C.Counter(map(tuple,x))-C.Counter(map(tuple,y))).elements()]
diff=[];n=0
for i,k in enumerate(sorted(cases)):
 arms={};f=path(k);h=digest(f)
 for arm in ([0,1] if i%2==0 else [1,0]):
  z=bins[arm];assert h==extra[k]['source'];p=root/f'{k}-{arm}.json'
  inputs=dict(lane=lanes[k],ref=ref,sha256=h,exe=digest(z),forces=live_genes(lanes[k]))
  if not p.exists():
   t0=time.monotonic();ts=cpu();ans=replay(z,f,last_turn=1000);assert not ans['trouble'],ans['trouble']
   p.write_text(json.dumps(dict(inputs=inputs,game=ans,wall=time.monotonic()-t0,cpu=cpu()-ts))+'\n')
  run=read(p);assert run['inputs']==inputs
  arms[arm]=run['game']['decisions']
 assert len(arms[0])==len(arms[1])>0; before=len(diff)
 for j,(a,b) in enumerate(zip(arms[0],arms[1])):
  assert a[:2]==b[:2]
  n+=1
  if a==b:continue
  diff.append(dict(tag=k,frame_index=j,turn=a[0],frame=a[1],old=minus(a[2],b[2]),new=minus(b[2],a[2])))
 print(k,len(arms[0]),len(diff)-before,'changes',diff[before]['turn'] if len(diff)>before else '')
print('total',len(cases),n,len(diff),len(set(v['tag'] for v in diff)))
if not os.environ.get('REPLAY_ONE'):(root/'comparison.json').write_text(json.dumps(dict(games=len(cases),frames=n,diffs=diff),indent=1)+'\n')
