"""Observe canonical host production orders on an append-only prefix. Check offered item in same city and same turn."""
from pairs import LAB,digest
from live_decisions import live_genes,replay,orders_of
from collections import Counter
import json,sys,gzip,os,time,tempfile,subprocess
from pathlib import Path
def read(f):return json.loads(f.read_text())
def diff(x,y):return [list(t) for t in (Counter(map(tuple,x))-Counter(map(tuple,y))).elements()]
root=LAB/'uu-host';m=read(root/'manifest.json');binaries=list(map(lambda t:Path(t).resolve(),sys.argv[1:3]))
study=root/os.environ.get('OBS_DIR','matched');study.mkdir(exist_ok=True)
mapping={'MAYA':'UNIT_MAYAN_HULCHE','NUBIA':'UNIT_NUBIAN_PITATI'}
def boards(p):
 with gzip.open(p) as lines:
  for line in lines:
   if b'"kind": "state"' in line or b'"kind":"state"' in line:
    a=json.loads(line)
    if a['turn']>60:break
    yield a
def compare_one(game,i):
 k=game['tag'];kind=mapping[game['civ']];lane=game['lane']
 link=root/(lane+'--'+k+'.gz')
 if not link.exists():link.symlink_to(k+'.gz')
 assert digest(link)==game['opening']
 active=sorted(live_genes(lane));assert 'outgunned-seat-opens-armed' in active
 table={}
 for arm in ([0,1] if i%2==0 else [1,0]):
  exe=binaries[arm];out=study/(k+f'-{arm}.json')
  source=dict(flags=active,exe=digest(exe),file=game['opening'],lane=lane)
  if not out.exists():
   t0=time.monotonic();ans=replay(exe,link,last_turn=60);assert not ans['trouble'],ans['trouble']
   out.write_text(json.dumps(dict(source=source,wall=time.monotonic()-t0,result=ans))+'\n')
  full=read(out);assert source==full['source']
  table[arm]=full['result']['decisions']
 diffs=[];n=0;vis={};eligible=0
 for a,b,z in zip(table[0],table[1],boards(link),strict=True):
  t=z['turn'];f=z.get('frame',0) or 0
  assert a[:2]==b[:2]==[t,f];n+=1
  if t<20:assert a==b,(k,t)
  if t>=20 and t not in vis:
   menu=[u['t'] for city in z['cities'] for u in city.get('buildable',[]) if u.get('t') in ('UNIT_ARCHER',kind)]
   vis[t]=menu
  if t>=20:eligible+=1
  if a==b:continue
  old=diff(a[2],b[2]);new=diff(b[2],a[2])
  offers=[]
  for action in new:
   if action[:2]==['produce',kind]:
    city=next(y for y in z['cities'] if str(y['id'])==action[2])
    menu=[u for u in city.get('buildable',[]) if u['t']==kind]
    offers.append(dict(city=city['name'],head=city.get('producing'),quote=menu,held=sum(1 for u in z['units'] if u.get('ranged',0)>=25),active=sum(1 for c in z['cities'] if c.get('producing')==kind)))
  diffs.append(dict(t=t,f=f,before=old,after=new,offer=offers))
 count=Counter(u for y in vis.values() for u in y)
 ret=dict(game=k,unit=kind,n=n,eligible=eligible,offers=count,dates=len(vis),diffs=diffs)
 print(k,kind,'all',n,'opening',eligible,'listed',dict(count),'changed',len(diffs),'extra unique units',sum(bool(z['offer']) for z in diffs),'first',next(((z['t'],z['f']) for z in diffs),None),flush=True)
 return ret
cases=[g for g in m if os.getenv('REPLAY_ONE','') in g['tag']]; assert cases
res=[compare_one(g,i) for i,g in enumerate(cases)]
if len(cases)==len(m):
 (study/'report.json').write_text(json.dumps(res,indent=1)+'\n')
