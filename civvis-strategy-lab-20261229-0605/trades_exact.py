"""Compare actual starts to offered food routes at the city of origin and elsewhere."""
import os,json,pathlib,math,collections as C
lab=pathlib.Path(os.environ['LAB'])
def coords(x):return x['x'],x['y']
def origin(r):return r['origin_x'],r['origin_y']
def dest(r):return (r['dest_x'],r['dest_y']) if 'dest_x' in r else (r['destination_x'],r['destination_y'])
def offered(c,route):
 pop=c['pop'];fd=route['yields']['food'];sur=c['food_surplus']
 if pop not in [3,6,9] or fd<=0:return
 ignore={'DISTRICT_CITY_CENTER','DISTRICT_AQUEDUCT','DISTRICT_BATH','DISTRICT_NEIGHBORHOOD','DISTRICT_MBANZA','DISTRICT_DAM','DISTRICT_CANAL','DISTRICT_SPACEPORT','DISTRICT_GOVERNMENT_PLAZA_UNUSED','DISTRICT_WONDER'}
 slots=sum(d['type'] not in ignore for d in c['districts'])
 if slots!=c['district_capacity'] or c['housing']-pop<2 or c['amenities']<c['amenities_needed'] or c['loyalty']<76:return
 rem=c['growth_threshold']-c['food']
 if rem<=0 or sur+fd<=0:return
 before=min(10,math.ceil(rem/sur)) if sur>0 else 10
 with_food=math.ceil(rem/(sur+fd))
 if with_food>=before:return
 return dict(saves=before-with_food,now=before,then=with_food,from_city=origin(route),to=dest(route),food=fd,production=route['yields']['production'],pop=pop)
def scan(path):
 prior=None;found=[]
 for raw in path.open():
  if '"kind":"state"' not in raw and '"kind": "state"' not in raw:continue
  b=json.loads(raw);turn=b['turn']
  if turn>125:break
  if b.get('kind')!='state' or not b.get('trade_routes') and not b.get('route_options'):
   prior=b;continue
  if prior:
   known={(r['trader'],origin(r),dest(r)) for r in prior.get('trade_routes',[])}
   for r in b.get('trade_routes',[]):
    if (r['trader'],origin(r),dest(r)) in known:continue
    origin_map={coords(c):c for c in prior['cities']}
    quotes=[z for z in prior.get('route_options',[]) if origin(z) in origin_map]
    u=next((u for u in prior.get('units',[]) if u.get('kind')=='UNIT_TRADER' and u['id']==r['trader']),None)
    same=[z for z in quotes if origin(z)==origin(r) and dest(z)==dest(r)]
    seat=origin_map.get(origin(r),{})
    row=dict(tag=path.parent.name,t=prior['turn'],frame=prior.get('frame'),route_at=turn,unit=r['trader'],idle=bool(u and u.get('moves',0)>0),native=bool(same),gold_ok=not(prior['gold_per_turn']<0 and prior['gold']<100),origins=len(set(origin(z) for z in quotes)),domestic=r['destination_player']==0,pop=seat.get('pop'),at=origin(r),to=dest(r),food=r['yields']['food'],production=r['yields']['production'],all=[],here=[],chosen=[])
    if u:row['trader_at']=coords(u)
    for opt in quotes:
     d=offered(origin_map[origin(opt)],opt)
     if not d:continue
     row['all'].append(d)
     if origin(opt)==origin(r):
      row['here'].append(d)
      if dest(opt)==dest(r):row['chosen'].append(d)
    found.append(row)
  prior=b
 return found
if __name__=='__main__':
 rr=[r for p in (lab/'replay').glob('*/events.jsonl') for r in scan(p)]
 (lab/'route-offers-exact.json').write_text(json.dumps(rr,indent=1)+'\n')
 for k in ('total','native','idle'):
  d=[r for r in rr if k=='total' or r['native'] and (k!='idle' or r['idle'])];print(k,len(d),'domestic',sum(q['domestic'] for q in d),'pop',C.Counter(q['pop'] for q in d),'other/at/chosen',*[sum(bool(r[x]) and r['gold_ok'] for r in d) for x in ('all','here','chosen')])
 for r in rr:
  if r['all'] and not r['here'] and r['native'] and r['gold_ok']:print(r['tag'],r['t'],r['at'],r['pop'],r['food'],r['production'],str(max(r['all'],key=lambda x:x['saves']))[:120])
