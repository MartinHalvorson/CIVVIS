from pathlib import Path
import os,json,collections as C,math
lab=Path(os.environ['LAB']);rules=json.load(open('data/districts.json'))
def spec(s):return s not in ['city_center','wonder','specialty','none'] and rules.get(s,{}).get('specialty',True)
def key(r):return (r['trader'],r['origin_x'],r['origin_y'],r['destination_x'],r['destination_y'])
def query():
 cases=[];counts=C.Counter();miss=set()
 def candidates(city):
  slots=sum(map(spec,city['districts']));found=sum(map(spec,city['building_districts']))
  cap=city['district_capacity'];p=city['pop']; h=city['housing']-p
  miss.update(x for x in city['districts']+city['building_districts'] if x not in rules)
  if p not in [3,6,9] or cap==None:return
  if h<2 or city['amenities']<city['amenities_needed'] or city['loyalty']<76:return
  used=slots+found
  if (slots>=cap)==(used==cap):return
  return dict(built=slots,foundations=found,cap=cap,pop=p,old=slots>=cap,new=used==cap,kind='over' if used>cap else 'placed')
 for row in json.loads((lab/'cohort.json').read_text()):
  r=row['game']['row'];p=lab/'turns'/(r['tag']+'.json')
  if not p.exists():continue
  data=json.loads(p.read_text())
  prev=None
  for vals in data.values():
   for b in vals:
    if prev:
     old={key(t) for t in prev['trade_routes']}
     for t in b['trade_routes']:
      if key(t) in old:continue
      counts['starts']+=1
      origin=(t['origin_x'],t['origin_y'])
      c=next((x for x in prev['cities'] if (x['x'],x['y'])==origin),None)
      if c is None or prev['gold_per_turn']<0 and prev['gold']<100:continue
      if (q:=candidates(c)):
       counts[q['kind']]+=1
       cases.append(dict(tag=r['tag'],lane=r['target'],t=prev['turn'],frame=prev['frame'],origin=origin,trader=t['trader'],food=t['yields']['food'],**q))
    prev=b
 print(counts,'distinct games',len(set(r['tag'] for r in cases)),'unknown districts',sorted(miss));print(C.Counter((r['lane'],r['kind']) for r in cases))
 (lab/'slot-candidates.json').write_text(json.dumps(cases,indent=1)+'\n')
if __name__=='__main__':query()
