"""Test full-memory order differences at c823e493a1. Offers, later jobs, and host observations remain distinct."""
from pairs import LAB,digest
import json,collections as C,sys
root=LAB/'native-post-fallback'
def read(f):return json.loads(f.read_text())
def minus(a,b):return sorted((C.Counter(map(tuple,a))-C.Counter(map(tuple,b))).elements())
def collect(f):
 cs=read(f);game=cs['run'];tag=cs['tag']
 base,arm=[read(root/(game+'--'+k+'.json'))for k in ['base',tag]]
 binary=LAB/'guard-pre/target/ci/civvis_orders'
 sha=digest(binary if binary.is_file() else LAB/'tested-bins/guard-base/civvis_orders');arch=digest(LAB/'history-replay'/('science--'+game+'.gz'))
 for k,d in zip(['base',tag],[base,arm]):
  assert [d['source'][p] for p in ['game','arm','binary','archive']]==[game,k,sha,arch]
 assert set(base['treatments'])^set(arm['treatments'])==set(tag.split('+'))
 assert base['genome']['production_on']==arm['genome']['production_on']
 if tag.endswith('monuments'):
  source=list(base['source']['flags'])
  for flag in tag.split('+'):
   i=source.index(flag);assert source[i-1]=='--with'
   del source[i-1:i+1]
  if 'adaptive-and-diplomat-monuments' in tag.split('+'):source+=['--without','adaptive-and-diplomat-monuments']
  assert arm['source']['flags']==source
 else:assert arm['source']['flags']==base['source']['flags']+['--with',tag]
 x,y=base['decisions'],arm['decisions'];assert list(x)==list(y) and len(x)==cs['frames']
 cases=[dict(frame=k,before=minus(x[k],y[k]),after=minus(y[k],x[k])) for k in x if x[k]!=y[k]]
 assert cases==json.loads(json.dumps(cs['differences']),object_hook=lambda r:{q:[tuple(z)for z in val] if q in ['before','after']else val for q,val in r.items()})
 turns=read(LAB/'turns'/(game+'.json'))
 def per(a):
  direct={};later={};sets=[];monuments={}
  for k,rows in a.items():
   t,frame,_=map(int,k.split('/'))
   for kind,verb,owner,*pos in rows:
    if verb=='UNIT_SPY' and kind in ['produce','produce_next']:
     p=direct if kind=='produce' else later;p.setdefault(t,[]).append((frame,owner))
    if verb=='BUILDING_MONUMENT' and kind=='produce':
     monuments.setdefault(t,[]).append((frame,owner))
    if kind=='policy_deck' and 'POLICY_SERFDOM'in verb:
     sets.append((t,frame))
  return dict(first_direct=min(direct,default=None),turns_direct=sorted(direct),turns_later=sorted(later),serfdom=sets,monument_first=min(monuments,default=None),monument_turns=sorted(monuments))
 def old_or_new(c,n,b):return any(v[0]=='policy_deck' and 'POLICY_SERFDOM'in v[1] for v in c[n])
 decks=[];bys=C.Counter()
 for v in cases:
  k=v['frame'];t,i,_=map(int,k.split('/'))
  bys.update(set(o[0]for o in v['before']+v['after']))
  if not any(o[0]=='policy_deck' for o in v['before']+v['after']):continue
  board=turns[str(t)][0 if not i else -1]
  def now(a):return next((o[1].split(',')for o in a[k] if o[0]=='policy_deck'),['POLICY_'+p.upper() for p in board['policies']])
  before,after=map(lambda a:set(now(a)),(x,y))
  queue=[(z['name'],z['production_turns'])for z in board['cities']if z['producing']=='UNIT_BUILDER']
  decks.append(dict(turn=t,frame=i,added=sorted(after-before),removed=sorted(before-after),now=[('POLICY_SERFDOM' in c)for c in [before,after]],queue=queue))
 return dict(game=game,tag=tag,decisions=len(x),events=len(cases),kinds=dict(bys),changed_turns=len(set(q['frame'].split('/')[0]for q in cases)),first=cases[0]['frame'] if cases else None,base=per(x),arm=per(y),decks=decks)
rows=[collect(f)for f in sorted(root.glob('*.diff'))]
for tag in sorted(set(r['tag']for r in rows)):
 entries=[r for r in rows if r['tag']==tag]
 if '--all' in sys.argv:assert len(entries)==7
 print(tag,len(entries),sum(r['decisions']for r in entries),sum(r['events']for r in entries),sum(r['changed_turns']for r in entries),sum(bool(r['events'])for r in entries))
 if 'spy' in tag or 'spies' in tag:
  for r in entries:
   print(' ',r['game'][-12:],r['first'],*(r[k]['first_direct'] for k in ['base','arm']),*(len(r[k]['turns_direct'])for k in ['base','arm']))
 if tag=='builder-charge-window':
  print(' ',C.Counter(tuple(row['now'])for r in entries for row in r['decks'] if row['frame']==0))
(LAB/'native-results.json').write_text(json.dumps(rows,indent=1)+'\n')
