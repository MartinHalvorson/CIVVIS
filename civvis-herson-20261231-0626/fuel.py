from machine import *
from rhai_war_fit import hexdist
import math
def within(a,b):return hexdist(a,b,74)<=6
def fuelrows(case):
 labs=[v for v in load(case['tag'])['states']if any(c['has'][2]and not (c['power']or{}).get('fully_powered',True)for c in v['cities'])]
 if not labs:return
 turns={s['turn']for s in labs}
 for l in gzip.open(case['file']):
  if b'"kind": "state"' not in l and b'"kind":"state"'not in l:continue
  if b'"frame": 0,'not in l and b'"frame":0,'not in l and b'"frame"'in l:continue
  x=json.loads(l);t=x['turn']
  if t not in turns or x.get('terminal_snapshot'):continue
  turns.remove(t)
  yield from grid(x,case,t)
def grid(x,case,t):
  cities=x['cities']
  def loc(c):return c['x'],c['y']
  def zone(c):
   return next((d for d in c.get('districts',[])if d.get('complete')and not d.get('pillaged')and d['type'] in ('DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HANSA','DISTRICT_OPPIDUM')),None)
  def working(c,b):
   return b in c.get('buildings',[]) and b not in c.get('pillaged_buildings',[])
  def dark(c):return working(c,'BUILDING_RESEARCH_LAB') and not c['power']['fully_powered'] and any(d.get('complete')and not d.get('pillaged')and d['type'] in campus for d in c.get('districts',[]))
  def orders(v):return [e['t']for e in v.get('buildable',[])]
  power='BUILDING_COAL_POWER_PLANT'
  plants=[loc(zone(c))for c in cities if zone(c) and working(c,power)]
  rivals=[z for z in x['rivals'] if not z.get('at_war')]
  def quote(f):return max([(z.get('tradeable_strategics')or{}).get('RESOURCE_'+f,0)for z in rivals]+[0])
  def reach(p):return sum(dark(c)and within(loc(c),p)for c in cities)
  def need(c,net):
   z=c['power']
   if z['fully_powered_by_active_project']:return 0
   return math.ceil(max(0,z['required']-z['free']-net*z['temporary'])/4)
  covered=[c for c in cities if any(within(loc(c),p)for p in plants)]
  ready=[loc(zone(c))for c in cities if zone(c) and power in orders(c)]
  lights=[c for c in covered if c['power']['fully_powered']]
  old=sum(need(c,True)for c in covered);new=sum(need(c,False)for c in covered)
  bank=x['strategic_resources'].get("RESOURCE_COAL",0);rate=x['strategic_resource_income'].get('RESOURCE_COAL',0)
  q=dict(tag=case['tag'],t=t,gold=x['gold'],income=x['gold_per_turn'],coal=bank,rate=rate,quote=quote('COAL'),dark=sum(map(dark,cities)),plants=len(plants),in_reach=max(map(reach,plants),default=0),buildable=max(map(reach,ready),default=0),net=old,gross=new,powered=len(lights),oil=x['strategic_resources'].get('RESOURCE_OIL',0),oilrate=x['strategic_resource_income'].get('RESOURCE_OIL',0),oilplants=sum(working(c,'BUILDING_OIL_POWER_PLANT')or working(c,'BUILDING_POWER_PLANT')for c in cities))
  yield q
def flag(row):
 return row['gold']>=100 and row['income']>=0 and row['in_reach']>=2 and row['coal']<10 and row['rate']>0 and row['net']<=row['rate']<row['gross']
if __name__=='__main__':
 data=[r for case in group(sys.argv[1])for r in fuelrows(case)]
 write_csv('fuel-'+sys.argv[1],data)
 for pure in [data,[r for r in data if r['in_reach']>=2],list(filter(flag,data)),[r for r in data if flag(r) and r['quote']>=10]]:
  print(len(pure),len({r['tag']for r in pure}),sum(r['dark']for r in pure),sum(r['in_reach']for r in pure))
 print(collections.Counter(r['tag']for r in data if flag(r)and r['quote']>=10))
 for q in [r for r in data if flag(r)and r['quote']>=10][::10][:4]:print(q)
