import sys,json,collections as C,statistics as S
from pairs import LAB
for label in sys.argv[1:]:
 data=json.loads((LAB/('plots-check-'+label+'.json')).read_text())
 def rule(r):
  w=r['receipt']
  return not w['resource'] and tuple(w['yields'][:2]) in ((1,2),(2,2),(1,3))and not any(w['yields'][2:])
 v=[r for r in data if rule(r) and r['spare'] and r['current'] and r['order_count']==1 and r['verified']]
 print(label,'cheaper offer',sum(o['delta']>0 for o in data),len(data),sum(o['delta']for o in data))
 for name,d in [('any',v),('one', [r for r in v if len(r['spare'])==1]),('two',[r for r in v if len(r['spare'])>=2]),('unique city',[r for r in v if any(not p[-1] for p in r['spare'])]),('alternatives',[r for r in data if rule(r)and not r['spare']])]:
  def delta(a,f,n):return a.get(f,10000)-a['receipt']['t']<=n
  def interest(a,n):return any(delta(a,k,n) for k in ('improved','feature_gone','built')) or min(a['assigned'],default=1e6)-a['receipt']['t']<=n
  print(name,'n',len(d),'used10',sum(bool(r['receipt']['worked']) for r in d),'any benefit10',sum(interest(r,10)for r in d),'any benefit30',sum(interest(r,30)for r in d),'full30',sum(len(r['sample'])==30 for r in d),'turns',round(S.mean(len(r['assigned'])for r in d),2)if d else None,'gold',sum(r['receipt']['price']for r in d))
