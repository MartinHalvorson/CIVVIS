"""Explore one common research endpoint using integer sign permutations. One family over all completed contrasts."""
from pathlib import Path
from collections import Counter,defaultdict
import json,csv,math,gzip,statistics as st
def signed(v):
 assert all(int(x)==x for x in v)
 values=[int(abs(x))for x in v if x];delta=int(abs(sum(v)));n=len(values)
 if delta==0:return 1.
 if sum(values)==delta:return 2/(2**n)
 # k, the sum of the magnitudes assigned a negative sign, has coefficients of prod(1+x**m).
 # positive tail: total - 2*k >= delta. Reflect the negative tail.
 top=(sum(values)-delta)//2
 a=[1]+[0]*top
 seen=0
 for d in values:
  seen+=d
  for j in range(min(seen,top),d-1,-1):a[j]+=a[j-d]
 return (2*sum(a))/(2**n)
def check():
 from itertools import product
 for v in [[1,1,1],[1,3,-4,2,4],[2,2,2,-2,0],[1,1,-1],[-4,-3,1,4],[1,1,-1,-1],[0],[1,2,-3,-2,-3,0,1,-1,-3,-5]]:
  assert signed(v)==sum(abs(sum(x*y for x,y in zip(v,z)))>=abs(sum(v)) for z in product([-1,1],repeat=len(v)))/2**len(v)
check()
def eligible(r):return all(r[p+f]for p in ['base_','test_']for f in ['cities_60','techs_60'])
def score(v,key,filter_live=False):
 def val(x,p):return float(x[p+'_'+key+'_60'])
 def usable(r):return all(r[p+'_'+key+'_60'] and (not filter_live or float(r[p+'_cities_60'])>0) for p in ['base','test'])
 return [val(x,'test')-val(x,'base')for x in v if usable(x)]
def stats(v):
 return (st.fmean(v),st.stdev(v)/len(v)**.5)if len(v)>1 else ('','')
summary={(x['run'],x['rule']):x for x in csv.DictReader(open('comparisons.csv'))}
by=defaultdict(list)
with gzip.open('paired-games.csv.gz','rt') as f:
 for q in csv.DictReader(f):
  by[q['run'],q['rule']].append({k:v for k,v in q.items()if k.endswith('_60') or k=='block'})
assert set(summary)==set(by)
rows=[]
for (name,rule),items in by.items():
 meta=summary[name,rule];v=[x for x in items if eligible(x)]
 assert len(items)==int(meta['pairs'])
 d=score(v,'techs');e=score(v,'techs',True)
 r={k:meta[k]for k in ['run','rule','experiment','profile','seat_bonus','pairs','gained','lost']}
 r.update(n=len(v),n_both_cities=len(e),base_holds=sum(float(x['base_cities_60'])>0 for x in v),test_holds=sum(float(x['test_cities_60'])>0 for x in v),higher=sum(i>0 for i in d),lower=sum(i<0 for i in d),exact_sign_flip=signed(d))
 r['both_holding_delta'],r['both_holding_se']=stats(e)
 for key in ['techs','cities','population','science','production','culture','military','trade_routes']:
  arr=score(v,key);assert len(arr)==len(d)
  r[key+'_delta'],r[key+'_se']=stats(arr)
 g=defaultdict(list)
 for x,z in zip(v,d,strict=True):g[('0' if meta['category']=='code check' else x['block'])].append(z)
 r['block_means']=' '.join(f"{q}={st.fmean(g[q]):+.3f}" for q in sorted(g))
 r['all_blocks_gain']=int(len(g)>=2 and all(sum(l)>0 for l in g.values()))
 rows.append(r)
running=0
for i,row in enumerate(sorted(rows,key=lambda x:x['exact_sign_flip'])):
 running=max(running,min(1,(len(rows)-i)*row['exact_sign_flip']));row['holm_p']=running
with open('technology-60.csv','w')as f:
 w=csv.DictWriter(f,fieldnames=list(rows[0]));w.writeheader();w.writerows(rows)
print(len(rows),'rows, misses',sum(int(x['pairs'])-x['n']for x in rows),'Holm under 5%',sum(x['holm_p']<.05 for x in rows))
for x in sorted(rows,key=lambda x:abs(x['techs_delta']),reverse=True)[:7]:
 print(x['run'],x['experiment'][:35],'%+.2f ±%.2f (%.3f)'%(x['techs_delta'],x['techs_se'],x['holm_p']),x['test_holds']-x['base_holds'],'both %+.3f'%x['both_holding_delta'])
