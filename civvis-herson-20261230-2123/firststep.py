import json,gzip
from pathlib import Path
from rhai_war_fit import hexdist as D
cases=json.load(open("cases.json"))+json.load(open("extra.json"))
def inspect(r):
 tag=r['tag'];t=r['t'];q=next(v for v in cases if v['tag']==tag)
 a=r['baseline']['at'];u=r['baseline']['uid'];b=[r['baseline']['x'],r['baseline']['y']]
 print(tag,t,a,b,u,r['baseline']['verified'])
 for l in gzip.open(q['file']):
  if b'"kind": "state"'in l or b'"kind":"state"'in l:
   s=json.loads(l)
   if s['turn']<t:continue
   if s['turn']>t+5:break
   if s['turn']==t and s.get('frame',0)==r['f']:
    tr=[(v['kind'],v['x'],v['y'])for e in s['rivals']if e.get('at_war')for v in e.get('units',[])if v.get('combat')and D((v['x'],v['y']),a,74)<=2]
    print('adjacent',[p for p in [(i,j)for i in range(a[0]-1,a[0]+2)for j in range(a[1]-1,a[1]+2)] if D(a,p,74)==1 and D(p,b,74)<D(a,b,74)],'troops',tr)
   if (s['turn']==t and s.get('frame',0)>r['f']+1) or (s['turn']>t and s.get('frame',0)): continue
   print(s['turn'],s.get('frame',0),[(v['x'],v['y'])for v in s['units']if v['id']==u],[(v['destination_x'],v['destination_y'])for v in s.get('trade_routes',[])if v['trader']==u],end=' ')
  if b'TRADE_ROUTE'in l and len(l)<1300 and b'order_'in l:
   v=json.loads(l)
   if v.get('subject')==u and v.get('turn')==t:print(v.get('kind'),v.get('reason',''))
 print()
for f in ['holdout/decision-comparison.json','decision-comparison.json']:
 if Path(f).is_file():
  for r in json.load(open(f))['records']:inspect(r)
