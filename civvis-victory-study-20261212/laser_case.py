import json,os,sys,collections
from pathlib import Path
d=Path(os.environ['D'])
def states(tag):
 q={}
 for f in sorted((d/'flight-detail').glob(tag+'*')):
  for raw in f.open():
   x=json.loads(raw)
   q[x['t']]=x
 return q
if __name__=='__main__':
 rows=states(sys.argv[1])
 for t,r in sorted(rows.items()):
  if t<161:continue
  x=r['seat']
  cs=sorted(r['cities'],key=lambda c:c['id'])
  if t==161:
   print(cs[0].get('power'))
   print(x['strategic_resources'])
   print(cs[0]['buildable'].keys()if isinstance(cs[0]['buildable'],dict)else str(next((a for a in cs[0]['buildable']if 'LASER'in str(a)),None))[:200])
  def cell(c):
   q=c.get('power')or{}
   return str(c['id'])[-3:]+' '+str(c.get('producing')or'-').replace('PROJECT_','').replace('TERRESTRIAL_LASER','T').replace('ORBITAL_LASER','O')[:7]+'/'+str(c['production_progress'])+'/'+str(c['production_turns'])+' '+','.join(str(v) for v in q.values())[:19]
  print(t,x['science_victory_points'],x['science_victory_points_per_turn'],*[cell(c)for c in cs])
