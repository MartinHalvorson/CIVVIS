"""Export a portable, unit-level summary of the observations behind the report."""
import csv,json
from pathlib import Path
from read import hs,home,better
def table(name,rows):
 with Path(name).open("w",newline="")as f:
  writer=csv.DictWriter(f,fieldnames=rows[0].keys())
  writer.writeheader()
  writer.writerows(rows)

offers=[]
for q in hs:
 opts=q["others"]+[q["m"]]
 used=[a for a in better(q) if any(x["t"]==q["t"] and x["uid"]!=q["uid"] and x["tag"]==q["tag"] and q["origin"]==x["origin"] and a["dest"]==x["m"]["dest"] and x["m"]["dest_player"]==0 for x in hs)]
 item=dict(game=q["tag"],turn=q["t"],frame=q["f"],trader=q["uid"],lane=q["lane"],verified=int(q["verified"]),home=int(home(q)),domestic_available=int(any(o["dest_player"]==0 for o in opts)),foreign_available=int(any(o["dest_player"]!=0 for o in opts)),at_war=int(q["war"]),absent_after_5=q["gone"],better_domestic=len(better(q)),taken_by_another=len(used))
 offers.append(item)
table("offers.csv",offers)
changes=[]
for d in [".","holdout","fresh"]:
 data=json.loads(Path(d,"safe-comparison.json").read_text())
 for r in data["records"]:
  z=r["baseline"]or r["candidate"]
  row=dict(cohort={".":"first","holdout":"additional","fresh":"independent"}[d],game=r["tag"],frame_index=r["idx"],turn=r["t"],frame=r["f"],trader=z["uid"],origin=z["city"],lane=r["lane"],verified=z["verified"],absent_after_5=z["gone"])
  for k in ('baseline','candidate'):
   v=r[k]
   row[k]=None if not v else (str(v['x'])+','+str(v['y']))
   for y in ('food','production','gold','science','culture','faith'):
    row[k+'_'+y]=v['pay'][y]if v and v.get('pay') else None
  changes.append(row)
table("changed.csv",changes)
profiles=[]
for key in ('gold','food'):
 data=json.load(open(key+'-comparison.json'))
 for r in data['records']:
  z=r['baseline']
  rec=dict(rule='Production'if key=='gold'else 'Food',game=r['tag'],frame_index=r['idx'],turn=r['t'],trader=z['uid'],origin=z['city'],pop=z['pop'],original_verified=z['verified'])
  for state,side in [('candidate','off'),('baseline','on')]:
   z=r[state]
   rec['domestic_'+side]=int(z['home'])if z else None
   for y in ('food','production','gold','culture','science','faith'):
    rec[y+'_'+side]=z['pay'][y]if z and z.get('pay')else None
  if r['candidate']:
   assert r['baseline']['at']==r['candidate']['at'] and r['baseline']['uid']==r['candidate']['uid']
  profiles.append(rec)
table('quoted.csv',profiles)
print(len(offers),len(changes),len(profiles))

