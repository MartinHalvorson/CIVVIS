"""Describe opportunities for the first active Trader, using only recorded choices and host menus."""
from pairs import LAB,digest
import json,collections as C,statistics as st
def read(p):return json.loads(p.read_text())
def one(r):
 v=r['turns'];d=read(LAB/'turns'/(r['tag']+'.json'));lane=r['lane']
 t0=next(x['t']for x,y in v if x['cap']>0);te=next(x['t']for x,y in v if x['routes']>0)
 empty=[];wait=[]
 for x,y in v:
  t=x['t']
  if not t0<=t<te:continue
  state=d[str(t)][0];assert state['frame']==x['f']
  candidates=[(c['menu']['UNIT_TRADER'][1],i,c)for i,c in enumerate(state['cities']) if (c['menu'].get('UNIT_TRADER')or[0,0])[1] and c['menu']['UNIT_TRADER'][1]>0]
  soon,cid,c=min(candidates,default=(None,None,{}))
  cleared=y['routes']+y['free']>0
  after=next((z for z in d[str(t)][-1]['cities']if z['id']==c.get('id')),{})
  q=dict(t=t,after=after.get('producing'),name=c.get('name'),id=c.get('id'),pop=c.get('pop'),cities=x['cities'],head=c.get('producing'),soon=soon,head_turns=c.get('production_turns'),paid=c.get('production_progress'),war=x['war'],stock=x['stock'],pay=x['can_pay'],train=bool(x['train']),waiting=bool(x['free']),new=cleared)
  if x['missing']:
   empty.append(q)
   if not x['can_pay']and not x['train'] and not cleared and soon and soon<=6:wait.append(q)
 return dict(game=r['tag'],lane=lane,t0=t0,te=te,delay=te-t0,opportunity=empty,shortest=wait)
def describe(data):
 w=[o for x in data for o in x['shortest']];g=[o for x in data for o in x['opportunity']]
 print(len(data),'starts','lag medians',*[st.median(x[k]for x in data) for k in ('t0','te','delay')],'>=20',sum(x['delay']>=20 for x in data))
 print('missing',len(g),'training',sum(x['train']for x in g),'can pay',sum(x['pay']for x in g),'filled that turn',sum(x['pay'] and x['new']for x in g))
 print(len(w),'short options, median gold',st.median(x['stock']for x in w),'peacetime',sum(not x['war']for x in w),C.Counter(o['head']for o in w).most_common(10))
 print('peacetime empty queues',C.Counter(z['after'] for z in w if z['head']is None and not z['war']))
 print('quick idle',[(d['game'][-10:],q['t'])for d in data for q in d['shortest']if q['head']is None and not q['war']][:12])
 return w
d=[one(read(f))for f in sorted((LAB/'route-slots').glob('*.json'))];assert len(d)==40
w=describe(d);s=describe([o for o in d if o['lane']=='science'])
(LAB/'route-delay.json').write_text(json.dumps(d,indent=1)+'\n')
