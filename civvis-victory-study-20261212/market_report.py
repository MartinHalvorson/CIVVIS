import json,os,sys,collections,math,statistics
from pathlib import Path
d=Path(os.environ['D'])
sys.path.insert(0,str(d/'evidence'))
from market import *
base=d/'market'
allcases=load(base/'games.json')
def visible():
 return {t:load(f)for t in allcases if (f:=base/(t+'.json')).exists()}

def opportunities(r):
 b=r['bank']
 cands=[c for c in r['cities'] if c['ground'] and c['ground']>0]
 have=any(c['orbital']is not None or c['head']==SPACE for c in r['cities'])
 if not r['offworld'] or r['goal']!=25 or r['speed']!=1 or r['eta'] is None or r['eta']<=3:return
 yield 'speed1'
 if have:return
 yield 'no_orbital'
 cands=[c for c in cands if stalled(c)]
 if not cands:return
 yield 'deficit'
 if b is None or b<0 or b>=15 or r['income'] is None or r['income']>0:return
 yield 'short'
 if not r.get('seller') or r['seller']<17-b or r['gold']<200 or r['gpt']<0:return
 yield 'supply'
 if any(c['head']==GROUND and c['progress']>0 for c in cands):
  yield 'paid'
 if any(c['head']==GROUND and c['progress']>0 and c['production']>0 and c['cost']>0 and 2+math.ceil(c['cost']/c['production'])<min(r['eta'],r['rival']if r['rival']is not None else 250,250-r['turn'])for c in cands):
  yield 'ready'
if __name__=='__main__':
 x=visible()
 for win in (0,1):
  counts=Counter()
  for t,v in x.items():
   src=allcases[t]
   if win!=src['own']:continue
   stats=Counter(y for r in v for y in opportunities(r))
   counts.update(stats.keys())
   if stats['short']or stats['supply']:
    print(win,t,src['mask'],len(v),'offworld',sum(r['offworld']for r in v),max(r['speed']for r in v), 'deficit, affordable, paid, timely',*(stats[k]for k in ('deficit','supply','paid','ready')),'max bank',max(r['bank']or 0 for r in v))
   counts['visible']+=1
   if any(r['offworld']for r in v):counts['offworld']+=1
  print(win,counts)
