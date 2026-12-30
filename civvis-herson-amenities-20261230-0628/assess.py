import collections as c,json,sys,math,itertools,functools
from rounds import run,home
def answer(d,perms=None):
 left=set();choices={}
 for p in d['old']:
  opts=set(d['menu'][p])-left
  if perms!=None:want=next((v for v in perms[p] if v in opts),None)
  else:want=d['observed'][p]
  if want is None:
   if opts:return
  else:
   if want not in opts:return
   left.add(want)
  choices[p]=want,opts
 before=len(left)
 @functools.cache
 def count(i,held):
  if i==len(d['new']):return {len(held)}
  p=d['new'][i];prior,bids=choices[p]
  now=set(d['menu'][p])-held
  if not now:return count(i+1,held)
  allowed=now if prior not in now else ({prior}|(now-bids))
  return set().union(*(count(i+1,held|{v}) for v in allowed))
 after=count(0,frozenset())
 return before,min(after),max(after)
def history(label):
 a=json.load(open(label+'.json'));rows=[]
 for r in a:
  for d in r['rounds']:
   asks=d['deal_offer']
   if len(asks)<2:continue
   d['old']=[str(x['target']) for x in asks]
   d['observed']={str(x['target']):x['want'].split(';')[0] if x.get('want') else None for x in asks}
   rows.append(d)
 print(label,len(a),'games',len(rows),'multi-offers',sum(len(d['old']) for d in rows),'asks')
 check=c.Counter();games=c.Counter()
 good=[]
 for d in rows:
  why='included'
  if len(set(d['old']))!=len(d['old']):why='repeat'
  elif any(not d['menu'].get(p) for p in d['old']):why='unavailable'
  elif any(x['reason']not in ('asked','buy_no_luxury') for x in d['deal_offer']):why='other'
  check[why]+=1
  if why=='included':good.append(d)
 print('eligibility',check);run(good);b=c.Counter();excl=c.Counter();changed=[];acc=[]
 for d in good:
  change=d['new']!=d['old']
  score=answer(d)
  if score==None:excl[change]+=1;continue
  acc.append(d)
  before,lo,hi=score
  d['bounds']=score
  if change:
   changed.append(d)
   games[d['tag']]+=lo-before
  b.update(dict(changed=int(change),n=1,asks=len(d['old']),old=before,low=lo,high=hi,gains=int(lo>before),losses=int(lo<before)))
 print('inconsistent with all pending',excl,'valid',dict(b),'games changed',len(games),'game gains',sum(x>0 for x in games.values()),'worst loss',min(games.values(),default=0))
 print('baseline closes on moved rounds',sum(len(q['deal_closed']) for q in changed),'of',sum(d['bounds'][0] for d in changed),'submitted; submitted changed subset',tuple(sum(r['bounds'][i] for r in changed)for i in range(3)))
 for d in [q for q in changed if q['bounds'][0]!=q['bounds'][1]][:3]:print(d['tag'],d['t'],d['old'],d['new'],d['bounds'])
 json.dump(changed,open(label+'-moved.json','w'),indent=1)
 json.dump(acc,open(label+'-paired.json','w'))
if __name__=='__main__':
 for label in sys.argv[1:]:history(label)
