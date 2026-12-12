import sys,json
from package_study import *
sys.path.insert(0,str(out))
import flight
r=flight.cohort()
rows=[]
for tag,rec in sorted(r.items(),key=lambda item:(item[1]["cohort"]!="T11 restored",item[0])):
 path=d/'flights'/(tag+'.json')
 if not path.exists()and 'partial'in sys.argv:continue
 result=read(path)
 if "final_pads"in result:
  rows.append(result);continue
 turns={}
 for seg in result['segments'].split():
  turns.update({int(t):v['spaceport']for t,v in read(d/'telemetry'/seg)['turns'].items()})
 turns={t:v for t,v in turns.items()if t<=result['last']}
 assert rec['maxturn']==str(result['last']),tag
 if rec['offworld_mission']!=str(result['offworld']or ''):print(tag,'offworld mismatch',rec['offworld_mission'],result['offworld'])
 rows.append(flight.with_pads(result,turns))
print('turns checked',len(rows))
if 'partial' not in sys.argv:
 assert len(rows)==215
 dump_csv(out/'flights.csv',rows)
 flight.report()
