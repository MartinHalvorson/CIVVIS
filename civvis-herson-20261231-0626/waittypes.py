from machine import *
def pending(case):
 d=load(case['tag']);states=d['states'];byturn={x['turn']:x for x in states}
 for s in states:
  t=s['turn']
  for c in s['cities']:
   h=c['head']
   if not h or c['damaged']:continue
   for k,group in enumerate(families):
    b=next((q for q in group if q in c['offers']),None)
    if not b or c['has'][k]:continue
    if h in group: continue
    v=c['offers'][b]
    p=v.get("p")
    if not p or p>20 or p<=0:continue
    nxt=byturn.get(t+1)
    following=next((u for u in nxt['cities']if u['xy']==c['xy']),None) if nxt else None
    future=None if not following else following['head']
    turns=c['left']
    if not turns or turns<=1 or c['hp']>0:continue
    yield dict(tag=case['tag'],t=t,city=c['name'],cid=c['id'],k=k,need=b,head=h,progress=c['invested'],cost=v['c'],newpr=v.get('pr'),p=p,left=turns,war=s['war'],gov=c['gov'],sci=s['science'],production=c['prod'],power=c['power'],future=future,finished=following and following['has'][k],stay=h==future)
if __name__=='__main__':
 a=[x for c in group(sys.argv[1]) for x in pending(c)];write_csv(sys.argv[1]+'-waiting',a)
 for k in range(3):
  v=[r for r in a if r['k']==k and r['stay']]
  print(k,len(v),collections.Counter(r['head'] for r in v).most_common(9))
  u=[r for r in v if r['p']<=5 and r['newpr']>0 and not r['war']];print('invested <=5',len(u),collections.Counter(r['head']for r in u).most_common(6))
 v=[r for r in a if r['head']==grants];print('grants',len(v),len({r['tag'] for r in v}),sum(r['stay']for r in v))
 for r in v[::max(1,len(v)//8)]: print(r['tag'][-16:],r['t'],r['city'],r['need'],r['p'],r['newpr'],r['left'],r['future'])
