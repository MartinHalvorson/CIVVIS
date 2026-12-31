from fuel import grid,write_csv
import json,gzip,sys,collections,itertools,re,csv
from pathlib import Path
def states(case):
 for l in gzip.open(case['file']):
  if b'"kind": "state"' not in l and b'"kind":"state"'not in l:continue
  s=json.loads(l)
  if s.get('terminal_snapshot'):break
  yield s
def readcases(group):
 dataset=json.load(open(group+'-selected.json'))
 assert len(dataset['rows'])==len([z for z in cases.values()if z['group']==group])
 assert len(set(z['tag'] for z in dataset['rows']))==len(dataset['rows'])
 assert sum(z['frames']for z in dataset['rows'])==dataset['count']
 print(group,len(dataset['rows']),dataset['count'],'changes',len(dataset['changes']))
 bytag=collections.defaultdict(dict)
 for r in dataset['changes']:bytag[r['tag']][r['idx']]=r
 for tag,recs in bytag.items():
  q=cases[tag];read=0
  for idx,s in enumerate(states(q)):
   if idx not in recs:continue
   r=recs[idx];read+=1
   assert s['run']==tag and s['turn']==r['turn']and s.get('frame',0)==r['frame']
   snap=next(grid(s,q,r['turn']))
   asks=[a for a in r['add']if a['kind']=='buy' and a['verb'].startswith('RESOURCE_COAL=')]
   extra=[a for a in r['add'] if a not in asks]
   record=dict(group=group,idx=idx,frame=r['frame'],**snap,drops=len(r['drop']),extras=len(extra),ask=len(asks))
   if asks:
    assert len(asks)==1
    order=asks[0]
    seller=next(x for x in s['rivals']if x['player']==order['subject'])
    amount=int(order['verb'].split('=')[1])
    listed=seller['tradeable_strategics']['RESOURCE_COAL']
    record.update(seller=order['subject'],listed=listed,peace=int(not seller['at_war']),amount=amount,cap=order['x'])
    assert not seller['at_war']and 10<=amount<=min(listed,20) and order['x']>0
   yield record
  assert read==len(recs)
 print('added',collections.Counter((a['kind'],a['verb'])for r in dataset['changes']for a in r['add']).most_common(10))
 print('dropped',collections.Counter((a['kind'],a['verb'])for r in dataset['changes']for a in r['drop']).most_common(10))
cases={r['tag']:r for r in json.load(open('cases.json'))}
for group in sys.argv[1:]:
 rows=list(readcases(group))
 write_csv('selected-'+group,rows)
 bought=[x for x in rows if x['ask']]
 print('new',len(bought),'boards',len({(x['tag'],x['t'])for x in bought}),'games',len({x['tag'] for x in bought}),'first',sum(x['frame']==0 for x in bought))
 if not bought:continue
 for k in ['dark','in_reach','quote','amount','cap','coal','rate','net','gross','oilplants','drops','extras','peace']:
  print(k,min(x[k]for x in bought),max(x[k] for x in bought),end=' | ')
 print()
 print('unexpected',sum(not(x['in_reach']>=2 and x['coal']<10 and x['net']<=x['rate']<x['gross']and x['rate']>0 and x['oilplants']==0) for x in bought))
 print('games',collections.Counter(x['tag']for x in bought))
