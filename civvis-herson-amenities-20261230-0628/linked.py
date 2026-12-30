"""Check how many archived market requests the fully replayed controller also issues with matching menus, partners and ordering."""
import json,collections as c,sys
from pathlib import Path
data=json.load(open('replays-study-recent-holdout.json'))
recordings=json.load(open('cases.json'))
p={(d['tag'],d['t']):d for l in ['study','recent','holdout'] for d in json.load(open(l+'-moved.json'))}
counts=c.Counter();joins=[]
for d in data['changes']:
 r=p.get((d['tag'],d['t']))
 if not r:counts['different decisions']+=1;continue
 if r['old']!=d['old'] or r['new']!=d['new'] or d['frame']!=r['frame']:counts['different set or frame']+=1;continue
 if any(r['menu'][k]!=d['menu'][k]for k in d['old']):counts['different menu']+=1;continue
 counts['same choices']+=1
 extra=r['bounds'][1]-r['bounds'][0]
 counts['extra']+=extra
 if all(ask[3]==off.get('ceiling')for ask,off in zip(d['prior'],r['deal_offer'])):
  counts['same ceilings']+=1
  counts['extra at same ceiling']+=extra
 joins.append(dict(**d,bounds=r['bounds']))
print(data['counts'], data['by_label']);print(counts)
print('matched games',len(set(t['tag']for t in joins)))
json.dump(dict(counts=counts,rows=joins),open('linked.json','w'),indent=1)
