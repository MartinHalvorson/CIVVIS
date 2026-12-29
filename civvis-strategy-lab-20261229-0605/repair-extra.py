"""Look only at the first wait, and only one uniquely observed site per game."""
from pairs import LAB,digest,summary
from watch_source import play
from pathlib import Path
import os,re,json,sys,collections as C,statistics as st
def read(p):return json.loads(p.read_text())
def wait(line,seat):
 k=re.match(r't(\d+) p'+str(seat)+r' Expansion Builder waits to continue the (.+?) repair \| ',line)
 return (int(k[1]),k[2]) if k else None
def tiles(board):return {tuple(pos):(imp,res,p)for c in board['cities'] for pos,imp,p,res in c['improved']}
def window(time,point,t,arms):
 def inspect(states):
  for h in range(1,11):
   current=states.get(time+h)
   if current is None:return 'ended'
   field=tiles(current).get(point)
   if field is None or field[:2]!=t[:2]:return 'lost-or-changed'
   if not field[2]:return h
  return 11
 return [inspect(row) for row in arms]
def one(label):
 d=LAB/label
 if label=='repair-exact':games=[dict(seed=1862925000,seat=5)]
 else:games=sorted(read(d/'proof.json'),key=lambda o:o['seed'])
 if label!='repair-exact':assert len(games)==read(d/'manifest.json')['n']
 observations=[]
 for v in games:
  seed=v['seed'];seat=v['seat'];j,=d.glob(f'test*.jsonl.journal.{seed}.txt')
  first=next((x for line in j.open() if(x:=wait(line,seat))),None)
  if not first:continue
  observations.append((seed,*first))
 print(label,len(observations),'games with a wait, of',len(games),flush=True)
 res=[]
 for k,(s,t,resource) in enumerate(observations[12:]):
  arm={m:play(label,m,s) for m in (['base','test'] if k%2==0 else ['test','base'])}
  a,b=arm['base'],arm['test']
  if a.get(t)!=b.get(t) or not a.get(t):
   q=dict(seed=s,why='already diverged',t=t)
  else:
   sites={key:o for key,o in tiles(a[t]).items() if o[1]==resource and o[2]}
   if len(sites)!=1:q=dict(seed=s,why='unclear site',t=t,count=len(sites))
   else:
    point,=sites
    elapsed=window(t,point,sites[point],[a,b])
    q=dict(seed=s,why='observed',point=point,resource=resource,t=t,elapsed=elapsed)
    if t+1 in a and t+1 in b:
     q['builders']=[[u for u in x[t+1]['builders'] if u not in y[t+1]['builders']] for x,y in [(a,b),(b,a)]]
  res.append(q)
  print(label,s,t,resource,q['why'],q.get('elapsed',None),flush=True)
 (LAB/(label+'-extra-waits.json')).write_text(json.dumps(dict(games=len(games),opportunities=len(observations),sample=res),indent=1)+'\n')
 return res
def main(labels):
 r=[o for label in labels for o in one(label)]
 z=[b-a for o in r if o['why']=='observed' for a,b in [o['elapsed']] if type(a)==type(b)==int]
 print(len(z),'complete pairs',C.Counter('same' if i==0 else 'faster' if i<0 else 'slower' for i in z),summary(z))
if __name__=='__main__':main(sys.argv[1:])
