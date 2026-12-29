"""Own units only. A nearby unit's combat value is not a path or an accepted order."""
from pathlib import Path
from repairs_native import dis,xy
from live_status import tree_blobs
import os,json,collections as C,io,gzip,statistics as st
l=Path(os.environ['LAB']);ref=(l/'start-revisions.txt').read_text().splitlines()[1]
drops=json.loads((l/'city-drops.json').read_text());index=C.defaultdict(list)
for d in drops:index[d['tag']].append(d)
root=l/'garrisons-v2';root.mkdir(exist_ok=True);units=json.load(open('data/units.json'))
def inside(g,x):return (x['turn'],x['frame']) if x else None
def read(g,lines):
 wanted=set(n for r in index[g] for n in range(r['turn']-6,r['next']+2));w=74;boards={};news=[];combat=[];high=20
 for line in lines:
  if not any(b in line for b in [b'"tiles"',b'"state"',b'"city_lost"',b'"combat"']):continue
  if b'"kind": "tiles"' in line or b'"kind":"tiles"' in line:
   if w==74 and len(boards)==0:
    v=json.loads(line);w=v.get('width',w)
   continue
  v=json.loads(line);t=v.get('turn');k=v['kind']
  if k=='state' and not v.get('terminal_snapshot'):
   ours=[u for u in v['units'] if u.get('combat',0)>0 and not u.get('embarked') and not u.get('class','').endswith(('AIR_FIGHTER','AIR_BOMBER'))]
   high=max([high]+[u['combat'] for u in ours if u.get('class','').split('_')[-1] not in ['BOMBER','FIGHTER']])
   if t not in wanted:continue
   board=dict(turn=t,frame=v['frame'],high=high,ours=ours,them=v.get('hostiles',[])+[dict(u,player=r['player']) for r in v.get('rivals',[]) if r.get('at_war') for u in r.get('units',[])],cities=v['cities'],gold=v.get('gold'),research=v.get('research'))
   boards.setdefault(t,[board,board])[-1]=board
  elif k=='city_lost':news.append(v)
  elif k=='combat' and t in wanted:
   op=v.get('defender',{})
   if op.get('player')==0:combat.append(v)
 rows=[]
 for r in index[g]:
  t=r['turn'];pos=tuple(r['pos']);frames=[];c=None
  for turn in range(t-6,t+1):
   if turn not in boards:continue
   for order,b in enumerate(boards[turn]):
    current=next((z for z in b['cities'] if xy(z)==pos),None)
    if not current:continue
    c=current
    def group(f):
     res=[]
     for u in b[f]:
      if u.get('x')==None or u.get('y')==None:continue
      dist=dis(xy(u),pos,w)
      if dist>6:continue
      res.append({k:u.get(k) for k in ('id','player','kind','combat','ranged','hp','moves','max_moves','x','y','formation','class','fortify_turns')}|dict(d=dist,kind=u.get('kind',u.get('type'))))
     return sorted(res,key=lambda u:(u['d'],-u['combat']))
    ours=group('ours');op=group('them')
    cc=next((u for u in ours if u['d']==0),None)
    ceiling=max(10,b['high']-10,cc['combat'] if cc else 0)
    options=[u for u in ours if u['d']==1 and u.get('hp',0)>=80 and u['combat']>=ceiling+5]
    frames.append(dict(t=turn,frame=b['frame'],phase=order,city=c['id'],owner=c.get('original_owner'),defense=c['defense'],damage=c['damage'],head=c.get('producing'),loyalty=c['loyalty'],high=b['high'],gold=b['gold'],ours=ours,them=op,guard=cc,options=options))
  if not c:continue
  lost=next((z for z in news if z['city']==c['id'] and abs(z['turn']-r['next'])<=1),None)
  blows=[z for z in combat if z['defender'].get('x')==pos[0] and z['defender'].get('y')==pos[1] and t-3<=z['turn']<=r['next'] and z['defender'].get('type')!='unit']
  rows.append(dict(**r,reported=lost,frames=frames,blows=blows))
 (root/(g+'.json')).write_text(json.dumps(rows))
missing=[]
for g in sorted(index):
 if (root/(g+'.json')).exists():continue
 f=next((l/d/g/'events.jsonl' for d in ['replay','slot-boards','archer-boards'] if (l/d/g/'events.jsonl').exists()),None)
 if f:
  with f.open('rb') as lines:read(g,lines)
 else:missing.append('runs/'+g+'/events.jsonl.gz')
if missing:
 for p,b in tree_blobs(Path.cwd(),ref,missing):
  with gzip.GzipFile(fileobj=io.BytesIO(b)) as fh:read(p.split('/')[1],fh)
a=[r for g in index for r in json.load((root/(g+'.json')).open())]
print('drops',len(a),'host confirms',len([r for r in a if r['reported']]),'war',sum(bool(r['reported'] and r['reported']['at_war_when_held']) for r in a),'blows',sum(bool(r['blows']) for r in a))
for kind,y in [('all',a),('war,loyal', [r for r in a if r['reported'] and r['reported'].get('at_war_when_held') and r['loyalty']>25])]:
 fs=[r['frames'][-1] for r in y]
 print(kind,len(fs),'had guard',sum(f['guard']!=None for f in fs),'damaged',sum(f['damage']>0 for f in fs),'hostiles',sum(len(f['them'])>0 for f in fs),'stronger',sum(bool(f['options']) for f in fs),'ours <=2',sum(any(u['d']<=2 for u in f['ours']) for f in fs))
