"""Check opening clocks and the free policy window on matched first and last observations."""
from pairs import LAB,digest
from pathlib import Path
import gzip,collections as C,statistics as S,json,sys
def read(p):return json.loads(p.read_text())
def mid(q):
 v=list(q);return S.median(v) if v else None
SET='UNIT_SETTLER';CARD='POLICY_COLONIZATION'
def holds(a):return CARD in a.get('policies',[])
def active(x):
 return [(c['id'],c.get('production_turns')) for c in x['cities'] if c.get('producing')==SET and c.get('production_turns',0)>0]
def settler(u):return u['kind']==SET
def scan(k,m):
 p=Path(m['file']);assert digest(p)==m['source']
 opening={};last={};days={}
 with gzip.open(p)as f:
  for line in f:
   if b'"kind":"state"' not in line and b'"kind": "state"'not in line:continue
   a=json.loads(line);t=a['turn']
   if t>60:break
   if a.get('terminal_snapshot'):continue
   if t not in days:days[t]=[a,a]
   else:days[t][-1]=a
 r=dict(tag=k,lane=m['lane'],group=m['label'],days=len(days),settlers={},cities={},gap=[],policy=[],turns=[],soldiers=[],scouts=[])
 capital=None
 for t,(x,y) in days.items():
  if not x['cities']:continue
  if not capital:capital=(x['cities'][0]['id'],t)
  for n in [1,2,3,4,5,6]:
   if len(x['cities'])>=n:r['cities'].setdefault(str(n),t)
  for u in x['units']:
   if settler(u)and u['moves']>0 and t>capital[1]:
    r['settlers'].setdefault(str(u['id']),dict(t=t,city=any((c['x'],c['y'])==(u['x'],u['y'])for c in x['cities']),n=len(x['cities'])))
   if u['kind']=='UNIT_SCOUT'and u['id']not in r['scouts']and len(x['cities'])<3:r['scouts'].append(u['id'])
  a=active(x);b=active(y)
  paid=[(c['name'],c.get('producing'),d['pr'],d.get('c'),d['p'])for c in x['cities']if c.get('producing')!=SET for d in c.get('buildable',[])if d['t']==SET and d.get('pr',0)>0]
  if a or b or paid:
   r['turns'].append(dict(t=t,cities=len(x['cities']),a=a,b=b,paid=paid,war=any(v.get('at_war')for v in x.get('rivals',[]))))
  change=x.get('policy_change')or {}
  if (CARD not in x.get('available_policies',[])and not holds(x))or change.get('unlock_cost')!=0 or change.get('made'):continue
  if len(a)!=sum(c.get('producing')==SET for c in x['cities']):continue
  case='many' if len(a)>=2 else 'last' if a and a[0][1]==1 else 'one' if a else 'none'
  r['policy'].append(dict(t=t,f=y.get('frame',0),case=case,old=holds(x),new=holds(y),old_names=x.get('policies'),new_names=y.get('policies'),a=a,b=b,stable=a==b,war=any(v.get('at_war')for v in x.get('rivals',[])),change=y.get('policy_change')))
 return r
def report(rows):
 print(len(rows),'games')
 print('cities',[(i,len(a:=[x['cities'][i]for x in rows if i in x['cities']]),mid(a))for i in ['1','2','3','4','5','6']])
 print('settler',[(i,len(a:=[list(x['settlers'].values())[i]['t']for x in rows if len(x['settlers'])>i]),mid(a))for i in [0,1,2]])
 print('scouts',C.Counter(len(x['scouts']) for x in rows),'early paid work',C.Counter(sum(1 for q in x['turns'] if q['paid'] and q['cities']<3)for x in rows))
 for case in ['many','last','one','none']:
  a=[p for r in rows for p in r['policy']if p['case']==case]
  print(case,len(a),C.Counter((p['stable'],p['new'])for p in a),'stable applied',C.Counter((p['old'],p['new'])for p in a if p['stable']and(p['change']or{}).get('made')))
cases=read(LAB/'plots-logs/cases.json')
for grp in sys.argv[1:]:
 p=LAB/f'settle-opening-{grp}.json'
 if not p.exists():
  rows=[scan(k,u)for k,u in cases.items()if u['label']==grp]
  p.write_text(json.dumps(rows,indent=1)+'\n')
 rows=read(p)
 for s in [True,False]:
  print(grp,'science'if s else 'all');report([r for r in rows if not s or r['lane']=='science'])
