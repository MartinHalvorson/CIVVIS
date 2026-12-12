from pathlib import Path
from itertools import chain
import time,os,sys,subprocess as sp,json,gzip,io,hashlib,tempfile
from collections import Counter,defaultdict
d=Path(os.environ['D'])
def digest(b):return hashlib.sha256(b).hexdigest()
def canon(obj):return json.dumps(obj,sort_keys=True,separators=(',',':'))
brain=Path(os.getenv('DECIDER',str(d/'decider')))
env={k:v for k,v in os.environ.items() if not k.startswith(('CIVVIS_', 'TRIAL_'))}
env['CIVVIS_COMMIT']='342f7659d859f774d910b0930709efd7103586d5'
def row(b):
 if b'"state"'not in b:return
 q=json.loads(b)
 if q['kind']=='state':return q
def snapshots(lines,lane):
 # take first state of each turn, before new orders
 done=set(); latest=0
 for line_no,b in enumerate(lines,1):
  x=row(b)
  if not x or x['turn']<=latest:continue
  t=latest=x['turn']
  pol=x.get('policy_change')or{}
  turn_free=not pol.get('made')and pol.get('unlock_cost')==0
  band=any(u.get('kind')=='UNIT_ROCK_BAND'for u in x.get('units',[]))
  techs=x.get('techs')or[]
  civics=x.get('civics')or[]
  lab=lane=='science'and 'TECH_INDUSTRIALIZATION'in techs and 'TECH_CHEMISTRY'not in techs and not x.get('research')
  culture=lane=='culture'and 'CIVIC_HUMANISM'in civics and 'CIVIC_COLD_WAR'not in civics and not x.get('civic')
  for name,ok in [('early',t>=40),('policy',t>=60 and turn_free),
                  ('middle',t>=100 and turn_free),('later',t>=145),
                  ('research',lab),('civic',culture),('stage',lane=='culture'and band),('launch',lane=='science'and 'TECH_ROCKETRY'in x.get('techs',[]))]:
   if name not in done and ok:
    done.add(name)
    yield dict(name=name,turn=t,line=line_no,free=turn_free,band=band,science=x.get('science'),culture=x.get('culture'),cities=len(x['cities']))
    break
def options(lane,name):
 p=d/'arms'/lane/name
 m=json.loads((p/'arm.json').read_bytes())
 cmd=['--players','6','--max-turns','250','--victory',lane,'--resumed']
 for option in ['with','without']:
  path=p/(option+'.txt')
  if path.exists():
   for t in path.read_text().split():cmd+=['--'+option,t]
 return m,cmd
def orders(directory,turn,lane,name):
 m,cmd=options(lane,name)
 res=sp.run([str(brain),'--mirror',str(directory),'--turn',str(turn)]+cmd,stdout=sp.PIPE,stderr=sp.PIPE,env=env,timeout=180)
 if res.returncode:
  print(res.stderr[-470:]);res.check_returncode()
 messages=[json.loads(l)for l in res.stderr.splitlines()if l.startswith(b'{"')]
 g=next(q for q in messages if q.get('kind')=='genome')
 expected=set(m['active']); actual=set(g['treatments'])
 if expected!=actual:
  raise RuntimeError((lane,name,'expected not found',expected-actual,'unexpected',actual-expected))
 out=json.loads(res.stdout)
 if out['turn']!=turn:raise RuntimeError((lane,name,turn,out.get('turn'),out.get('note')))
 return out
def smoke():
 p=d/'board-probe'/'events.jsonl'
 with tempfile.TemporaryDirectory(dir=d)as tmp:
  f=Path(tmp)/'events.jsonl'
  with p.open('rb')as inp, f.open('wb')as out:
   num=0
   def dump():
    for l in inp:out.write(l);yield l
   for marker in snapshots(dump(),'culture'):
    out.flush()
    print(marker,flush=True)
    for a in ['base','culture-deck-seats-the-great-person-cards','full']:
     t=time.monotonic()
     q=orders(f.parent, marker['turn'],'culture',a)
     print(a,round(time.monotonic()-t,3),list(q)[:8],len(q['orders']),str(q['orders'][:2])[:200],flush=True)
     (d/'board-probe'/(a+'-'+marker['name']+'.json')).write_text(canon(q))
    num+=1
    if num>=2:break
if __name__=='__main__'and sys.argv[1:] == ['smoke']:smoke()
