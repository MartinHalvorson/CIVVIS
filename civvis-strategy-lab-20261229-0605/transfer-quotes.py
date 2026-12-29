"""Under what conditions can a later recorded observation say anything about a different first move?"""
from pairs import LAB,digest
import gzip,json,sys,collections as C
from pathlib import Path
def read(p):return json.loads(p.read_text())
db=LAB/'prototypes/native-transfer';cases=read(LAB/'plots-logs/cases.json')
for lane in sys.argv[1:]:
 out=[];summary=C.Counter()
 for game in read(db/(lane+'.json')):
  if not game['records']:continue
  src=Path(cases[game['game']]['file']);assert digest(src)==cases[game['game']]['source']
  first={};frames={}
  with gzip.open(src)as lines:
   for ln in lines:
    if b'"kind":"state"' not in ln and b'"kind": "state"'not in ln:continue
    board=json.loads(ln);t=board['turn']
    if t>101:break
    frames[t,board.get('frame')or 0]=board
    first.setdefault(t,board)
  for a in game['records']:
   initial=frames[a['t'],a['f']];later=first.get(a['t']+1)
   initial_slots=initial['trade_capacity']-len(initial.get('trade_routes',[]))
   assert initial_slots>0
   if not later:state='no next frame'
   elif a['still_quoted']:state='retained gains' if a['still_good']else 'weaker offer'
   elif later.get('trade_capacity',0)<=len(later.get('trade_routes',[])):state='no slot'
   else:state='not quoted with capacity'
   new=dict(a,group=game['group'],game=game['game'],initial_slots=initial_slots,later_slots=later['trade_capacity']-len(later.get('trade_routes',[])) if later else None,status=state)
   out.append(new);summary[game['group'],state,initial_slots]+=1
 print(lane,summary)
 (db/(lane+'-offers.json')).write_text(json.dumps(out,indent=1)+'\n')
