"""Measure the change in proposed payments at the same frozen observations and separate actual expenditures."""
from pairs import LAB,digest,summary
from pathlib import Path
import json,statistics as S,collections as C,math
def load(f):return json.loads(f.read_text())
root=LAB/'history-replay'/'plot'
cases=load(LAB/'plots-logs'/'cases.json')
readouts=[r for l in ('study','holdout')for r in load(LAB/('plots-check-'+l+'.json'))]
def key(t,f,tag,a):return (tag,t,f,int(a[2]),int(a[3]),int(a[4]))
ledger={(o['tag'],r['t'],r['frame'],r['cid'],*r['at']):o for o in readouts for r in [o['receipt']]}
assert len(ledger)==len(readouts)
assert all(q['verified'] and q['order_count']==1 for q in readouts)
def price(a):return float(a[1].split('=')[1])
report=load(root/'comparison.json')
assert len(cases)==report['games']
def plots(q):return [v for v in q if v[0]=='buy_plot']
def event(r):
 tag=r['tag'];t=r['turn'];f=r['frame']
 p=plots(r['old']);n=plots(r['new'])
 actual=[ledger[v]for a in p if(v:=key(t,f,tag,a))in ledger and ledger[v]['receipt']['price']==price(a)]
 return dict(r,**dict(label=cases[tag]['label'],bought=actual,old_quotes=[price(o)for o in p],new_quotes=[price(o)for o in n]))
all_d=[event(r)for r in report['diffs']]
for g in ['study','holdout','both']:
 d=[a for a in all_d if g=='both'or a['label']==g]
 k=[tag for tag,p in cases.items() if g=='both'or p['label']==g]
 f=[a for a in d if a['old_quotes']]
 actual=[c for a in f for c in a['bought']]
 print(g,len(k),len(set(a['tag']for a in d)),len(d),'differences,',len(f),'changing old purchase,',sum(bool(a['new_quotes'])for a in f),'replace,',sum(bool(a['new_quotes']) for a in d)-sum(bool(a['new_quotes'])for a in f),'new')
 print('changed Gold quotes totals',*(sum(sum(a[x+'_quotes'])for a in d)for x in ['old','new']))
 print('exact matches',len(actual),sum(v['receipt']['price']for v in actual),'unworked',sum(not v['receipt']['worked']for v in actual),'Gold',sum(v['receipt']['price']for v in actual if not v['receipt']['worked']),'no spare',sum(not v['spare'] for v in actual))
 print('old',C.Counter(b[0]for a in d for b in a['old']),'new',C.Counter(b[0]for a in d for b in a['new']))
 print('special',C.Counter(v['receipt']['resource']for v in actual),C.Counter(tuple(v['receipt']['yields'])for v in actual))
 if g!='both': continue
 pairs=[[load(root/f'{tag}-{i}.json')for i in (0,1)]for tag in k]
 print('all frames',sum(len(b['game']['decisions'])for a,b in pairs))
 for field in ['cpu','wall']:
  print(field,summary([100*math.log(b[field]/a[field])for a,b in pairs]))
 print('both arms',*[C.Counter(u[0]for z in pairs for r in z[i]['game']['decisions']for u in r[2] if 'buy'in u[0])for i in (0,1)])
 for a in d:
  if '29T042750Z'in a['tag'] or any(b[0]=='buy'for b in a['new']):print(a['tag'][-14:],a['turn'],a['frame'],a['old'][:1],a['new'][:2])
(LAB/'plot-decision-effects.json').write_text(json.dumps(all_d,indent=1)+'\n')
