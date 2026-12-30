import json,glob,collections as C,statistics as S
from pathlib import Path
xs=[json.load(open(f))for f in sorted(glob.glob("departures/*.json"))]
assert len(xs)==151
def nearby(q):return [o for o in q['others'] if o['dest_player']==0]
def home(q):return q['m']['dest_player']==0
def y(o,k):return o['yields'][k]
def eq(a,b):return all(y(a,k)>=y(b,k) for k in a['yields'])
def better(q):return [o for o in nearby(q) if eq(o,q['m'])and not eq(q['m'],o)]
def ties(q):return [o for o in nearby(q) if eq(o,q['m'])and eq(q['m'],o)]
def meal(q):return [o for o in nearby(q) if y(o,'food')>y(q['m'],'food')]
hs=[]
for x in xs:
 for q in x['h']:
  t=q['t'];u=q['uid'];v=x['turns']
  def loss(k):
   w=v.get(str(t+k))
   return None if not w else int(u not in w['alive']and u not in w['active'])
  q.update(label=x['label'],lane=x['lane'],gone=loss(5),gone1=loss(1),gone3=loss(3),verified=any(r['turn']==t and r.get('subject')==u and r['kind']=='order_verified' for r in x['orders']))
  hs.append(q)
def group(rs):
 print(len(rs),'verified',sum(q['verified']for q in rs),'own',sum(map(home,rs)),'foreign+option',sum(bool(nearby(q))and not home(q)for q in rs),'better',sum(bool(better(q))for q in rs),'ties',sum(bool(ties(q))for q in rs),'gone',sum(q['gone'] or 0 for q in rs))
if __name__=='__main__':
 for rule in [lambda q:True,lambda q:q['t']<50,home,lambda q:not home(q),lambda q:q['war'],lambda q:home(q)and q['war'],lambda q:q['gone']==1,lambda q:q['gone']==1 and home(q)and q['war'],lambda q:q['lane']=='science' ]:
  group([q for q in hs if rule(q)])
 print('better')
 for q in [q for q in hs if better(q)][:12]:
  print(q['tag'][-7:],q['t'],q['lane'],q['name'],q['war'],q['origin'],list(q['m']['yields'].values()),list(better(q)[0]['yields'].values()),q['gone'])
 print('lost with alt')
 for q in hs:
  if q['gone'] and ties(q) and home(q):
   print(q['tag'][-7:],q['t'],q['uid'],q['name'],q['origin'],q['war'],q['gone1'],q['gone3'],q['verified'])

