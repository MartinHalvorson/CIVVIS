"""Replay every winner flip on both original libraries. Distinguish immediate local repair and eventual loss."""
from watch_source import LAB,read,play,digest,game
from collections import Counter
import sys,json
def first_change(boards):
 x,y=boards;shared=sorted(set(x)&set(y))
 t=next(t for t in shared if x[t]!=y[t]);keys=[k for k in x[t]if x[t][k]!=y[t][k]]
 return t,keys
def religion(r,seat):
 a=[]
 for pid,civ,live,belief,cs in r['nations']:
  if live and cs:
   tally=Counter(c[3]for c in cs)
   a.append((pid,civ,len(cs),tally[seat],sum(c[2]for c in cs)))
 return a
def timeline(label,seed):
 d=LAB/label;proof=read(d/'proof.json');m=read(d/'manifest.json')
 s=next(r for r in proof if r['seed']==seed)
 k=(seed-m['start'])%(m['n']//16)
 sides=['base','test']
 results=[game(d/f'{a}-{16*k:03d}.jsonl',seed)for a in sides]
 for r in results:assert r['seat']==s['seat']
 z=[play(label,a,seed)for a in sides];t,keys=first_change(z)
 data=dict(start=t,changes=keys,seed=seed,civ=s['civ'],seat=s['seat'],lane=s['lane'],results=[{k:r[k] for k in ('winner','victory','turn','win','cities_lost','units_lost','cities','techs')}for r in results])
 print(label,seed,s['civ'],s['lane'],s['win'],'first',t,keys,'winners',[(x['victory'],x['turn'])for x in results],flush=True)
 rel=[r['winner']for r in results if r['victory']=='religious']
 if rel:
  who=rel[0]
  belief=next(x[3]for x in z[0][t-1]['nations']if x[0]==who)
  data.update(founder=who,belief=belief,history=[[(i,religion(a,belief))for i,a in board.items()if i>=t-1]for board in z])
  for hist in data['history']:
   print('allied cities',hist[0],hist[-1])
 if seed==1870800034:
  for name,v in zip(sides,z):
   snap=lambda r:{str(pos):(b,res)for c in r['cities']for pos,imp,b,res in c['improved']if res in ('cotton','iron')}
   for i in range(131,138):
    x=v[i]
    print(name,i,snap(x),'builders',len(x['builders']))
  print('before',z[0][t-1]['builders'])
  print('after',z[1][t]['builders'])
  for side in z:
   print([x for x in side[t]['actions']if 'RepairImprovement'in x or 'Improvement {'in x])
 return data
for label in sys.argv[1:]:
 d=LAB/label;r=read(d/'results.json')
 assert digest(d/'proof.json')==r['proof_hash']
 flips=[t['seed']for t in read(d/'proof.json')if t['win'][0]!=t['win'][1]]
 o=[timeline(label,s)for s in flips]
 assert len(o)==sum(r['flips'].values())
 (d/'swings.json').write_text(json.dumps(o,indent=1)+'\n')
 print(label,'confirmed',len(o),'flips')
