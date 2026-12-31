from machine import *
import csv,statistics
for g in ('dev','check'):
 info=list(csv.DictReader(open(g+'.csv')))
 q=list(csv.DictReader(open('actual-'+g+'.csv')))
 print(g,'n',len(info),collections.Counter(a['outcome'] for a in info),'observed',sum(int(a['observed']or 0)for a in info))
 print('requests',len(q),len({x['tag'] for x in q}),collections.Counter(x['verified']for x in q),collections.Counter('none' if not x['reply'] else 'zero' if int(x['payment'])==0 else 'over' if int(x['payment'])>int(x['ceiling'])else 'ok'for x in q))
 for x in q:
  if x['payment'] and int(x['payment'])>0 and x['budget']=='True':print(*[x[k]for k in ['tag','t','target','theirs','ours','payment','ceiling','coal','coal_next']])
 times=[]
 for c in info:
  if not c.get('oxford_option'):continue
  s=next(r for r in load(c['tag'])['states']if r['turn']==int(c['oxford_option']))
  vals=[a['offers'][oxford]['p']for a in s['cities'] if oxford in a['offers']and a['offers'][oxford]['p']>0]
  if vals:times.append(min(vals))
 print('Oxford',len(times),min(times),statistics.median(times),max(times))
