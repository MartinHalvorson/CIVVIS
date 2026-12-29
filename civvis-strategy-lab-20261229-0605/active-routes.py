"""Break down the gap between the menu, capacity and actual starts without treating a quote as a safe buy."""
from pairs import LAB,digest
from pathlib import Path
import json,gzip,sys,collections as C,statistics as st
def read(p):return json.loads(p.read_text())
folder=LAB/'route-slots';folder.mkdir(exist_ok=True)
def brief(q):
 t=q['turn'];cities=q['cities'];rr=q.get('trade_routes',[])
 cap=q.get('trade_capacity',0)or 0;used=len(rr)
 active={z['trader']for z in rr};bodies={u['id']for u in q['units']if u['kind']=='UNIT_TRADER'}
 free=bodies-active
 def prices(c):return [a['g']for a in c.get('purchasable',[])if a.get('t')=='UNIT_TRADER'and (a.get('g')or 0)>0]
 menu=[c['id'] for c in cities if any(p['t']=='UNIT_TRADER' for p in c.get('buildable',[]))]
 items=[(c['id'],n)for c in cities for n in prices(c)]
 training=[(c['id'],c.get('production_turns'),c.get('production_progress'))for c in cities if c.get('producing')=='UNIT_TRADER']
 return dict(t=t,f=q.get('frame')or 0,cities=len(cities),cap=cap,routes=used,bodies=len(bodies),active=len(active),paid=len(active & bodies),free=len(free),missing=max(0,cap-used-len(free)),stock=q['gold'],net=q['gold_per_turn'],quote=items,train=training,menu=menu,
             war=any(c.get('at_war')for c in q.get('rivals',[])),domestic=sum(v['destination_player']==q.get('player',0) for v in rr),can_pay=any(n<=q['gold']for _,n in items))
def collect(f):
 out=folder/(f.stem+'.json')
 if out.exists():
  v=read(out);assert digest(f)==v['digest'];return v
 raw={}
 with gzip.open(f) as stream:
  for line in stream:
   if b'"kind": "state"'not in line and b'"kind":"state"'not in line:continue
   q=json.loads(line);t=q['turn']
   if t>125:break
   if q.get('terminal_snapshot')or not q.get('cities'):continue
   r=brief(q)
   if t not in raw: raw[t]=[r,r]
   raw[t][1]=r
 d=dict(digest=digest(f),lane=f.name.split('--')[0],tag=f.stem.split('--')[1],turns=list(raw.values()))
 out.write_text(json.dumps(d)+'\n');return d
def overall(games):
 print('series',len(games))
 def count(r):
  opens=[x for x in r if x['cap']>x['routes']];unfilled=[x for x in r if x['missing']]
  free=[x for x in opens if x['free']]
  price=[x for x in unfilled if x['can_pay']]
  return len(r),sum(x['cap']for x in r),sum(x['routes']for x in r),len(opens),len(free),len(unfilled),len([x for x in unfilled if x['menu']]),len([x for x in unfilled if x['train']]),len(price),len([x for x in price if not x['war']])
 print('frames slots served open hasBody uncovered trainable training payable peace-payable')
 for t in [30,40,50,60,80,100,125,None]:
  print(t,*count([q[0]for g in games for q in g['turns']if (q[0]['t']==t if t else True)]))
 print('final',*count([q[1]for g in games for q in g['turns']]))
 c=C.Counter();opportunities=[]
 for g in games:
  t0=next((r['t'] for r,_ in g['turns'] if r['cap']>0),None)
  te=next((r['t'] for r,_ in g['turns'] if r['routes']>0),None)
  if t0 and te:c['started']+=1
  if len(games)<=7:print(g['tag'][-14:],t0,te)
  j=0;groups=[];current=[]
  for row in g['turns']:
   a,b=row;ready=a['missing'] and a['can_pay']
   if ready:
    c['pay']+=1
    c['filled-final']+=int(not b['missing']);c['body-final']+=int(b['free']>a['free'])
    if not a['war'] and not a['train'] and b['missing']:
     if current and current[-1]+1!=a['t']:groups.append(current);current=[]
     current.append(a['t'])
  if current:groups.append(current)
  for win in groups: opportunities.append((len(win),g['tag'],win[0],win[-1]))
 print(c,'consecutive unfilled peace with price',len(opportunities),'longest',sorted(opportunities,reverse=True)[:4])
if __name__=='__main__':
 mode=sys.argv[1]if len(sys.argv)>1 else 'science'
 allgames=sorted((LAB/'history-replay').glob('*--*.gz'))
 assert len(allgames)==40
 group=[collect(f)for f in allgames if mode=='all'or mode==f.name.split('--')[0]]
 overall(group)
