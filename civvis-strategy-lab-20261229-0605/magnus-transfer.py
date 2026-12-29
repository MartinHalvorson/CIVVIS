"""An upper bound on offered destinations for moving a Trader out of the governor's city."""
from pathlib import Path
from pairs import LAB,digest
import json,gzip,collections as C,sys,statistics as S
def read(p):return json.loads(p.read_text())
def xy(r):return r['x'],r['y']
def start(r):return r['origin_x'],r['origin_y']
def dest(r):return (r['dest_x'],r['dest_y'])if 'dest_x'in r else(r['destination_x'],r['destination_y'])
def scan(row):
 p=Path(row['file']);assert row['source']==digest(p)
 before=None;out=[]
 with gzip.open(p) as stream:
  for line in stream:
   if b'"kind": "state"'not in line and b'"kind":"state"'not in line:continue
   q=json.loads(line)
   prev,before=before,q
   if q['turn']>100:break
   if not prev or q.get('terminal_snapshot'):continue
   mg=next((u for u in prev.get('governors',[]) if u['type']=='GOVERNOR_THE_RESOURCE_MANAGER'and u.get('city_player')==0 and u.get('established')and not u.get('neutralized_turns')and 'GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS'in u['promotions']),None)
   if not mg:continue
   home=xy(mg)
   orig={xy(c):c for c in prev['cities']};last={(r['trader'],start(r),dest(r))for r in prev.get('trade_routes',[])}
   for r in q.get('trade_routes',[]):
    if start(r)!=home or home not in orig or (r['trader'],start(r),dest(r))in last:continue
    trader=next((u for u in prev['units']if u['kind']=='UNIT_TRADER'and u['id']==r['trader']and u['moves']>0 and xy(u)==home),None)
    offered=prev.get('route_options',[])
    chosen=next((v for v in offered if start(v)==home and dest(v)==dest(r)),None)
    if not trader or not chosen:continue
    c=orig[home];picked=chosen['yields']
    a=dict(game=row['tag'],label=row['label'],lane=row['lane'],turn=prev['turn'],frame=prev.get('frame',0),trader=trader['id'],from_xy=home,city=c['name'],population=c['pop'],build=c.get('producing'),quote=chosen,domestic=r['destination_player']==0,at_war=any(u.get('at_war')for u in prev.get('rivals',[])),gold=prev['gold'],net=prev['gold_per_turn'],alternatives=[])
    for o in offered:
     loc=start(o)
     if dest(o)!=home or o.get('dest_player')!=0 or loc==home or loc not in orig:continue
     v=orig[loc];y=o['yields'];skip=[]
     if a['at_war']:skip.append('war')
     if a['net']<0 and a['gold']<100:skip.append('cash')
     if (c.get('producing')or'').startswith(('UNIT_SETTLER','BUILDING_WALL','BUILDING_CASTLE','BUILDING_STAR_FORT'))or c.get('damage'):skip.append('ongoing work')
     if c.get('producing') in wonders:skip.append('wonder')
     if v['pop']>6 or v['pop']>=c['pop']:skip.append('size')
     if v['housing']<v['pop']+2:skip.append('housing')
     if v['amenities']<v['amenities_needed']:skip.append('amenities')
     if v['loyalty']<76 or v['damage']:skip.append('danger')
     if y['food']*9<=10*picked['food']:skip.append('food')
     if y['production']<picked['production']:skip.append('production')
     if any(y[k]*9<10*picked[k]for k in ('gold','culture','faith','science')):skip.append('other')
     a['alternatives'].append(dict(city=v['name'],at=loc,pop=v['pop'],housing=v['housing'],food_surplus=v['food_surplus'],quote=y,skip=skip,strict=not skip and y['production']*9>=10*picked['production']))
    out.append(a)
 return out
wonders={"BUILDING_"+k.upper()for k in read(LAB/"guard-pre/data/wonders.json")}
for label in sys.argv[1:]:
 path=LAB/('magnus-routes-'+label+'.json')
 if not path.exists():
  data=[u for r in read(LAB/'plots-logs/cases.json').values()if r['label']==label for u in scan(r)]
  path.write_text(json.dumps(data,indent=1)+'\n')
 data=read(path)
 for k,rows in [('all',data),('science',[r for r in data if r['lane']=='science'])]:
  a=[r for r in rows if r['alternatives']];b=[r for r in a if any(not t['skip']for t in r['alternatives'])];c=[r for r in b if any(t['strict']for t in r['alternatives'])]
  print(label,k,len(rows),sum(r['domestic']for r in rows),len(a),len(b),len(c),len({r['game']for r in c}))
  print(C.Counter(y for r in a for y in set.intersection(*[set(t['skip'])for t in r['alternatives']])))
