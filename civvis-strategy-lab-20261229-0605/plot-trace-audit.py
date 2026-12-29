"""Keep first divergences separate from later replays that reuse the host's original decisions."""
from pairs import LAB
from collections import Counter
import json,sys,gzip
from pathlib import Path
read=lambda p:json.loads(p.read_text())
entries=read(LAB/'plot-decision-effects.json')
d=LAB/'history-replay/plot'
effects=[]
rule='gold-buys-the-production-tile:'
for tag in sorted({o['tag']for o in entries}):
 a,b=[read(d/f'{tag}-trace{i}.json') for i in (0,1)]
 s=[r for r in entries if r['tag']==tag]
 assert len(s)==len(a['traces'])==len(b['traces'])
 for i,(v,x,y) in enumerate(zip(s,a['traces'],b['traces'])):
  assert x['row']==y['row'] and all(v[k]==w for k,w in x['row'].items())
  why=[sum(rule in q for q in z['why'])for z in(x,y)]
  if i==0 or v['old_quotes']:assert why[0]>=1
  row=dict(first=i==0,why=why,**v)
  effects.append(row)
  for u in v['bought']:
   assert u['receipt']['price']==v['old_quotes'][0]
   assert all(t[0]!='buy_plot' or t[3:]!=v['old'][0][3:]for t in v['new'] if v['old'][0][0]=='buy_plot')
assert len(effects)==len(entries)
n=[o for o in effects if o['first']]
print('first',len(n),sum(bool(o['old_quotes'])for o in n),sum(bool(o['new_quotes'])for o in n),sum(sum(o['old_quotes'])for o in n),sum(sum(o['new_quotes'])for o in n))
print('trading',Counter((o['first'],o['tag'])for o in effects if any(z[0]=='purchase' and z[1]=='UNIT_TRADER'for z in o['new'])))
for label,g in [('all',effects),('first',n),('study',[e for e in effects if e['label']=='study']),('holdout',[e for e in effects if e['label']=='holdout'])]:
 r=[(o,o['bought'][0]) for o in g if o['bought']]
 print(label,len(r),'in games',len({v['tag']for v,u in r}))
 for name,u in [('all',r),('skip',[pair for pair in r if not pair[0]['new_quotes']]),('swap',[pair for pair in r if pair[0]['new_quotes']])]:
  def interest(x,n):
   t=x['receipt']['t']
   return any(x.get(k,1e6)-t<=n for k in ['improved','feature_gone','built','districted'] if isinstance(x.get(k),int)) or min(x['assigned']+x['districted'],default=1e6)-t<=n
  print(' ',name,len(u),'quotes',int(sum(sum(v['old_quotes'])for v,x in u)),int(sum(sum(v['new_quotes'])for v,x in u)),'unworked',sum(not x['receipt']['worked']for v,x in u),'use10/30',sum(interest(x,10)for v,x in u),sum(interest(x,30)for v,x in u),'30 available',sum(len(x['sample'])==30 for v,x in u),'spares',Counter(len(o['spare'])for e,o in u))
 if label=='all':
  for v,x in r:
   if x['receipt']['worked']:print(x['tag'],v['turn'],x['receipt']['city']['name'],x['receipt']['price'],x['receipt']['worked'],v['new_quotes'])
