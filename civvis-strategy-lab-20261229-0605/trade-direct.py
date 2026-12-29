"""Compare the two arms directly on the same seeds, after seeing the control contrasts."""
from pairs import LAB
import json,runpy,sys,collections as C
args=sys.argv[1:];sys.argv=sys.argv[:1]
api=runpy.run_path(str(LAB/'trade-hosted.py'))
for name in args:
 m=api['load'](LAB/name/'manifest.json');data=api['load'](LAB/(name+'.paired.json'))
 by=[]
 for label in ['trader-fills-the-idle-route','gold-buys-the-idle-trader']:
  result={}
  for block in m.get('confirm_runs',[m]):
   p=next(q['jsonl']for q in block['arms'] if q['tag']==label)
   src=api['read'](p,data)
   assert not set(result)&set(src)
   result.update({s:(q['seat'],q['civ'],q['player_target'],q['game'],api['metrics'](q))for s,q in src.items()})
  by.append(result)
 x,y=by
 assert x.keys()==y.keys()and all(x[s][:4]==y[s][:4]for s in x)
 f=lambda q:{s:r[-1]for s,r in q.items()}
 z=api['paired'](f(x),f(y))
 print(name,'Gold only -> queue only',C.Counter((x[s][-1]['win']//100,y[s][-1]['win']//100)for s in x))
 for field in ['win','first','treasury40','route40','trade_routes60','military60','production100']:
  print(field,'%+.3f±%.3f'%(z[field]['mean'],z[field]['se']),end=' ')
 print()
 (LAB/(name+'-trade-direct.json')).write_text(json.dumps(z,indent=1)+'\n')
