"""Pair every observed decision. A repeat proposal to a fixed host state cannot create a second unit."""
from pairs import LAB,digest
from collections import Counter
from pathlib import Path
import sys,json
folder=LAB/'native-economic'
def read(f):return json.loads(f.read_text())
def subtract(a,b):return sorted((Counter(map(tuple,a))-Counter(map(tuple,b))).elements())
def stats(by):
 counts={}
 for frame,orders in by.items():
  t,f,_=map(int,frame.split('/'))
  for kind,verb,cid,*_ in orders:
   key=None
   if kind in ('produce','purchase','produce_next')and verb in ('UNIT_ARCHER','UNIT_TRADER','UNIT_SETTLER'):key=verb[5:].lower()+'_'+kind
   if kind=='unit'and verb in ('REMOVE_FEATURE','HARVEST_RESOURCE','TRADE_ROUTE','TELEPORT_TO_CITY'):key=verb.lower()
   if kind=='governor_assign'and 'RESOURCE_MANAGER'in verb:key='assign_magnus'
   if key:counts.setdefault(key,set()).add((t,cid))
 return {k:sorted(v)for k,v in counts.items()}
def role(tag):
 return {'chop-feeds-the-long-build':'remove_feature','outgunned-seat-opens-armed':'archer_produce','gold-buys-the-idle-trader':'trader_purchase','trader-fills-the-idle-route':'trader_produce','magnus-follows-settlers':'assign_magnus'}[tag]
def pair(p):
 r=read(p);game=r['run'];tag=r['tag'];a,b=[read(folder/f'{game}--{h}.json')for h in ['base',tag]]
 file=LAB/'history-replay'/('science--'+game+'.gz')
 assert a['source']['archive']==b['source']['archive']==digest(file)
 assert a['source']['binary']==b['source']['binary']==digest(LAB/'tested-bins/guard-base/civvis_orders')
 assert a['source']['game']==b['source']['game']==game
 assert a['source']['arm']=='base' and b['source']['arm']==tag
 assert set(b['treatments'])|{tag}==set(a['treatments']) and tag not in b['treatments']
 flags=list(a['source']['flags'])
 if tag in flags:
  i=flags.index(tag);assert flags[i-1]=='--with';del flags[i-1:i+1]
 assert b['source']['flags']==flags+([] if tag in ('outgunned-seat-opens-armed','chop-feeds-the-long-build')else ['--without',tag])
 x,y=[p['decisions']for p in [a,b]];assert list(x)==list(y)and len(x)==r['frames']
 diffs=[dict(frame=k,before=subtract(x[k],y[k]),after=subtract(y[k],x[k]))for k in x if x[k]!=y[k]]
 assert len(diffs)==r['changes'] and json.loads(json.dumps(diffs))==r['differences']
 q,w=stats(x),stats(y);k=role(tag)
 first=lambda s:min([u[0]for u in s.get(k,[])],default=None)
 return dict(game=game,frames=len(x),tag=tag,changes=len(diffs),turns=len(set(k['frame'].split('/')[0]for k in diffs)),direct=k,first_difference=diffs[0]if diffs else None,first=[first(q),first(w)],on=q,off=w)
rows=[pair(p)for p in sorted(folder.glob('*.diff'))]
for name in sorted(set(e['tag']for e in rows)):
 v=[q for q in rows if q['tag']==name]
 print(name,len(v),sum(x['frames']for x in v),sum(x['changes']for x in v),sum(x['turns']for x in v),'games',sum(x['changes']>0 for x in v))
 if '--all'in sys.argv:assert len(v)==7 and sum(x['frames']for x in v)==2459
 for k in sorted(set([role(name)])|({'trader_produce','trader_purchase','trade_route'}if 'trader'in name else set())):
  def count(tag):return sum(len(q[tag].get(k,[]))for q in v)
  print(' ',k,count('on'),count('off'))
 print(' first',[(e['game'][-12:],e['first'])for e in v if e['first'][0]!=e['first'][1]])
if '--all'in sys.argv:assert len(rows)==35
(LAB/'native-follow.json').write_text(json.dumps(rows,indent=1)+'\n')
