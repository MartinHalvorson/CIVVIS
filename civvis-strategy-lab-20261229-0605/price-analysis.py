from pairs import LAB
import json,statistics as st,collections as C,sys
def mid(a):return st.median(a)if a else None
def dist(a):return dict(n=len(a),median=mid(a),mean=round(st.fmean(a),2)if a else None,pos=sum(d>0 for d in a),neg=sum(d<0 for d in a),net=sum(a))
def measure(records):
 starts=[(x['tag'],m)for x in records for m in x['starts']]
 hints=[(x['tag'],m)for x in records for m in x['hints']]
 multiple=[m for g,m in starts if m['price_points']>=2]
 good=[m for g,m in starts if m['confirmed']and m['first_price']is not None]
 matched=[m for g,m in hints if m['result']=='same' and m['delta']is not None]
 timing=dist([m['delta']for m in matched]);day=[m['delta']for m in matched if m['lag']==1]
 summary=dict(games=len(records),foundation=len(starts),verified=sum(m['confirmed']for g,m in starts),reobserved=len(multiple),variable=sum(len(m['prices'])>1 for m in multiple),first=dist([m['first_price']for m in good]),lag=mid([m['first_lag']for m in good]),first_worked=sum(m['earliest']['work'] for m in good),first_active=sum(m['active']for m in good),hints=len(hints),hintgames=len(set(g for g,m in hints)),one_turn=sum(m['eta']==1 for g,m in hints),results=C.Counter(m['result']for g,m in hints),timing=timing,delay=mid([m['lag']for m in matched]),next_turn=dist(day),competing=sum(bool(m['earlier_other'])for m in matched),worked=sum((m['worked_while_waiting']or 0)>0 for m in matched))
 if '--detail'in sys.argv:
  print('variable',[(g,m['t'],m['typ'],m['prices'])for g,m in starts if len(m['prices'])>1][:4])
  print('exact',[(g,m['t'],m['name'],m['typ'],m['site'],m['delta'],m['lag'])for g,m in hints if (m['delta']or 0)>0][:4])
  print('decrease',[(g,m['name'],m['typ'],m['earliest']['t'],m['t'],m['paid'],m['first_price'])for g,m in starts if m in good and m['first_price']<0][:4])
 return summary
results={}
for group in [x for x in sys.argv[1:]if not x.startswith('--')]:
 data=json.loads((LAB/f'district-prices-{group}.json').read_text())
 for mode in ['all','science']:
  v=measure([x for x in data if mode=='all'or x['lane']=='science'])
  print(group,mode,v)
  results[group+'-'+mode]=v
if 'study'in sys.argv and 'holdout'in sys.argv:
 (LAB/'district-price-checks.json').write_text(json.dumps(results,indent=1)+'\n')
