"""Prove each selected order sequence differs only by the recorded additions or omissions."""
from pathlib import Path
import json,hashlib,gzip,csv,collections
def read(folder,tag):
 with gzip.open(Path(folder)/(tag+'.jsonl.gz'))as f:return f.read()
def genome(folder,tag):
 return next(json.loads(s)['treatments']for s in open(Path(folder)/(tag+'.log'))if s.startswith('{')and '"genome"'in s and json.loads(s).get('kind')=='genome')
def sha(b):return hashlib.sha256(b).hexdigest()
data=[];rules=set()
for g in ('dev','check'):
 study=json.load(open(g+'-selected.json'))
 changed={(x['tag'],x['idx']):x for x in study['changes']}
 removed=[];count=0
 for r in study['rows']:
  tag=r['tag'];x=read('out-before',tag);y=read('out-selected',tag)
  a=genome('out-before',tag);b=genome('out-selected',tag)
  assert set(a)==set(b) and 'science-power-buys-fuel'in a and len(set(a))==r['genome']
  rules.add(tuple(sorted(a)))
  n=0
  assert len(x.splitlines())==r['frames']==len(y.splitlines())
  if x!=y:
   for u,v in zip(x.splitlines(),y.splitlines(),strict=True):
    if u==v:continue
    before=json.loads(u);after=json.loads(v)
    assert before[:3]==after[:3]
    delta=changed[tag,before[0]]
    words=delta['add']+delta['drop']
    assert len(words)==1
    order=words[0]
    assert order['kind']=='buy' and order['verb'].startswith('RESOURCE_COAL=')
    longer,shorter=(after,before)if delta['add']else (before,after)
    assert longer[3].count(order)==1
    longer[3].remove(order)
    assert longer==shorter
    if delta['drop']:
     assert any(t['tag']==tag and t['turn']<delta['turn'] and t['add']==[order] for t in study['changes'])
     removed.append(delta['turn'])
    n+=1
  assert n==r['changed']
  count+=n
  data.append(dict(tag=tag,frames=r['frames'],differences=n,before=sha(x),selected=sha(y),genome=sha(json.dumps(sorted(a)).encode())))
 assert count==len(changed)
 print(g,len(study['rows']),count,removed)
print('distinct genomes',len(rules))
assert len(rules)==1
Path("planner-genome.txt").write_text('\n'.join(next(iter(rules)))+'\n')
with open('stream-check.csv','w',newline='')as f:
 w=csv.DictWriter(f,fieldnames=list(data[0]));w.writeheader();w.writerows(data)
