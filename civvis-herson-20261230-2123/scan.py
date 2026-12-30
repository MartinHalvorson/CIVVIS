import json,gzip,collections as C,sys
from pathlib import Path
def unitpos(u):return (u['x'],u['y'])
def origin(r):return (r['origin_x'],r['origin_y'])
def dest(r):return (r['dest_x'],r['dest_y'])if'dest_x'in r else(r['destination_x'],r['destination_y'])
def key(r):return (r['trader'],origin(r),dest(r))
def roster(v):
 return {u['id']:u for u in v.get('units',[])if u['kind']=='UNIT_TRADER'}
def scan(info):
 tag=info['tag'];out=Path('departures')/(tag+'.json')
 if out.exists():return
 h=[];attempts=[];orders=[];p=None;idle=[];purch=[];rr=[];turns={};count=C.Counter()
 for l in gzip.open(info['file']):
  if b'"kind": "state"'in l or b'"kind":"state"'in l:
   v=json.loads(l);t=v['turn']
   if t>102:break
   if v.get('terminal_snapshot'):continue
   routes=v.get('trade_routes',[]);bodies=roster(v);active={r['trader']for r in routes}
   cap=v.get('trade_capacity')or 0
   if t not in turns:
    turns[t]=dict(n=len(routes),own=sum(r['destination_player']==v.get('player',0)for r in routes),cap=cap,free=len(set(bodies)-active),alive=sorted(bodies),active=sorted(active))
   if p is not None:
    before={key(r)for r in p.get('trade_routes',[])};units=roster(p)
    for r in routes:
     if key(r)in before or p['turn']>99:continue
     count['new']+=1
     u=units.get(r['trader'])
     if not u or unitpos(u)!=origin(r):continue
     count['origin']+=1
     options=[o for o in p.get('route_options',[])if origin(o)==origin(r)]
     m=next((o for o in options if dest(o)==dest(r)and o['dest_player']==r['destination_player']),None)
     if not m:continue
     city=next(c for c in p['cities']if unitpos(c)==origin(r))
     other=[o for o in options if o is not m]
     count['match']+=1
     h.append(dict(tag=tag,t=p['turn'],f=p.get('frame'),t1=t,uid=r['trader'],moves=u['moves'],origin=origin(r),name=city['name'],pop=city['pop'],housing=city.get('housing'),surplus=city.get('food_surplus'),prod=city.get('production'),cash=p.get('gold'),net=p.get('gold_per_turn'),war=any(a.get('at_war') for a in p.get('rivals',[])),m=m,r=r,others=other))
   if t<=99:
    for uid,u in bodies.items():
     if uid in active:continue
     os=[o for o in v.get('route_options',[])if origin(o)==unitpos(u)]
     idle.append([t,v.get('frame'),uid,u['moves'],unitpos(u),len(routes),cap,len(os),sum(o['dest_player']==v.get('player',0)for o in os)])
   p=v
  elif b'TRADE_ROUTE'in l and len(l)<2200:
   d=json.loads(l)
   if d.get('verb')=='TRADE_ROUTE':orders.append(d)
 out.write_text(json.dumps(dict(tag=tag,lane=info['lane'],label=info['label'],h=h,idle=idle,orders=orders,turns=turns,c=count)))
cases=json.load(open('cases.json'))
for i,info in enumerate(cases):
 scan(info)
 if i%12==0:print(i,info['tag'],flush=True)
print('done',len(cases))
