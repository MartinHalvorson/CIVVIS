from collections import Counter,defaultdict
from pathlib import Path
import json
rows=json.load(open('bundle-report.json'))['rows']
v=json.load(open('history-replay/bundle/comparison.json'))['diffs']
def typ(a):
 t={z[0]for k in ('old','new')for z in a[k]}; j={z[1]for k in ('old','new')for z in a[k]if z[0]=='unit'}
 if 'buy_plot' in t:return 'plot'
 if len(t)==0:return 'reorder'
 if 'research' in t:return 'research'
 if 'produce' in t:return 'queue'
 if t-{'unit','preview'}:return '/'.join(sorted(t))
 if any(w.startswith('IMPROVE')for w in j):return 'builder'
 if 'TRADE_ROUTE' in j:return 'route'
 if 'RANGE_ATTACK' in j or 'preview' in t:return 'ranged'
 return '/'.join(sorted(j))or 'other'
f=[x['first']for x in rows if x['first']]
print('all',Counter(map(typ,v)).most_common(21))
print('first',Counter(map(typ,f)).most_common(21))
print('first T<=74',Counter(map(typ,[x for x in f if x['turn']<=74])))
print('largest',[(x['tag'],x['changed'],x['n'],x['first']['turn'],typ(x['first']))for x in sorted([x for x in rows if x['first']],key=lambda x:-x['changed'])[:7]])
print("other sample")
for x in f:
 if typ(x)!='plot':print(x['tag'],x['turn'],typ(x),x['old'][:1],x['new'][:1])
