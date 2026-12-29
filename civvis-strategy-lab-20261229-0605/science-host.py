"""Visible rivals only. Each observation comes from the fixed board at the first frame of turn."""
from pairs import LAB,digest
from pathlib import Path
import gzip,collections as C,json,statistics as S
def read(p):return json.loads(p.read_text())
def mid(v):
 a=list(v);return round(S.median(a),2) if a else None
def obs(k,a):
 p=Path(a['file']);assert digest(p)==a['source']
 seen={}
 with gzip.open(p)as stream:
  for l in stream:
   if b'"kind":"state"'not in l and b'"kind": "state"'not in l:continue
   s=json.loads(l);t=s['turn']
   if s.get('terminal_snapshot')or not s['cities']or t in seen or t not in [30,50,60,80,100,125,150]:continue
   r=[u for u in s['rivals'] if u.get('techs')!=None and u.get('science')!=None and not u.get('dead')]
   us=len(s['techs']);best=max((u['techs'] for u in r),default=None);yield_best=max((u['science'] for u in r),default=None)
   seen[t]=dict(n=len(r),city=len(s['cities']),techs=us,highest=best,gap=us-best if r else None,science=s['science'],highest_sci=yield_best,delta=s['science']-yield_best if r else None)
 return seen
def report(res):
 for t in [30,50,60,80,100,125,150]:
  allr=[v[t]for v in res.values()if t in v];rr=[v for v in allr if v['n']];n=len(rr)
  print(t,len(allr),mid(v['techs']for v in allr),mid(v['science']for v in allr),n,C.Counter(v['n'] for v in allr),*(mid(v[k]for v in rr)for k in ('gap','delta','highest','highest_sci')))
cases=read(LAB/'plots-logs/cases.json')
result={k:obs(k,a)for k,a in cases.items()if a['lane']=='science'}
(LAB/'science-host.json').write_text(json.dumps(result,indent=1)+'\n')
for group in ['study','holdout']:
 print(group);report({k:v for k,v in result.items()if cases[k]['label']==group})
