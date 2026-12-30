from pathlib import Path
import csv,json,math,statistics as s
r=Path('strategy-review.md').read_text()
def data(name):
 with open(name+'.csv')as f:return list(csv.DictReader(f))
raw=data('paired-outcomes')
assert len(raw)==1500 and len(set(x['seed']for x in raw))==900
for row in data('paired-games'):
 p=row['profile']
 tag=row['tag']
 rows=[x for x in raw if (x['profile'],x['rule'])==(p,tag)]
 assert len(rows)==300 and len(set(x['seed']for x in rows))==300
 blocks=[]
 for b in ('0','1'):
  wins=[sum(x['ending_'+a].startswith('win-')for x in rows if x['block']==b) for a in ('off','on')]
  blocks.append('%d → %d'%tuple(wins))
  assert blocks[-1] in r
 d=[int(x['ending_on'].startswith('win-'))-int(x['ending_off'].startswith('win-'))for x in rows]
 u,l=d.count(1),d.count(-1)
 prob=min(1,2*sum(math.comb(u+l,k)for k in range(min(u,l)+1))/2**(u+l))
 assert math.isclose(float(row['p']),prob)
 for m in ('production','science','luxuries'):
  v=[float(x[m+'_100_on'])-float(x[m+'_100_off'])for x in rows]
  assert math.isclose(float(row[m+'_100_mean']),s.mean(v),abs_tol=1e-8)
 if p!='unassisted':
  fmt=lambda x:f'{x:+.2f}'.replace('-','−')
  assert ' | '.join(blocks)+f" | {u} / {l} | {fmt(100*s.mean(d))} ± {100*s.stdev(d)/math.sqrt(300):.2f} | {prob:.3f} | {row['status']}" in r
 else:
  assert (u,l)==(20,5) and f'p = {prob:.4f}' in r
 print(p,tag,blocks,round(prob,5))
z=data('trade-rounds')
assert len(z)==769 and all(x['requested_min_after']==x['requested_max_after']for x in z)
for p,row in json.loads(Path('trade-effect.json').read_text()).items():
 t=[x for x in z if x['cohort']==p]
 a=[len(t)]+[sum(int(x[k])for x in t)for k in ('asked','requested_before','requested_min_after')]
 assert ' | '.join(map(str,a))in r and a==[row[k]for k in ('rounds','slots','old','new')]
 print(p,a)
assert [sum(int(x['asked'])-int(x[k])for x in z)for k in ('requested_before','requested_min_after')]==[63,45]
