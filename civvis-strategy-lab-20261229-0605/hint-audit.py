"""Historical build hints and production receipts to check against the new controller's proposals."""
import json,collections as C,gzip
from pairs import LAB,digest
from pathlib import Path
def read(name):return json.loads((LAB/name).read_text())
files=read('plots-logs/cases.json');cases=[]
for group in ['study','holdout']:
 examples=read('district-prices-'+group+'.json')
 for pack in examples:
  n=pack['tag'];f=Path(files[n]['file']);assert pack['source']==digest(f)
  hist=C.defaultdict(set);ordered=[];first_hints={}
  with gzip.open(f)as fh:
   for line in fh:
    if b'"build_hint"'not in line and b'"order_verified"'not in line:continue
    event=json.loads(line);t=event['turn']
    if t>102:break
    if event['kind']=='build_hint':
     cid=event['city'];kind=event['item']
     hist[t,cid].add(kind)
     if kind in ('DISTRICT_CAMPUS','DISTRICT_COMMERCIAL_HUB','DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HARBOR')and t<=90:
      first_hints.setdefault((cid,kind),t)
    elif event['kind']=='order_verified'and event.get('order_kind')=='produce':
     ordered.append((t,event.get('subject'),event.get('verb')))
  for hint in pack['hints']:
   k=(hint['t'],hint['cid']);historical=hint['typ']in hist.get(k,())
   if historical:assert first_hints[hint['cid'],hint['typ']]<=hint['t']
   true_starts=[q for q in pack['starts']if q['cid']==k[1] and q['typ']==hint['typ']and k[0]<=q['t']<=k[0]+10]
   if hint['result']=='same'and hint['delta']is not None:
    assert len(true_starts)==1 and true_starts[0]['site']==hint['site'] and true_starts[0]['confirmed']
   cases.append(dict(tag=n,group=group,**hint,historical=historical,any_hint=bool(hist.get(k)),original=list(hist.get(k,[]))))
subset=lambda g,cond:[v for v in cases if v['group']==g and cond(v)]
for group in ['study','holdout']:
 for category,fn in [('all',lambda x:True),('matched',lambda x:x['historical']),('unworked',lambda x:not x['work']),('peace-unworked',lambda x:not (x['work']or x['war'])),('unique',lambda x:x['n']==1)]:
  d=subset(group,fn);a=[v['delta']for v in d if v['delta']!=None];print(group,category,len(d),dict(C.Counter(v['result']for v in d)),len(a),'net',sum(a),'better',sum(x>0 for x in a))
(LAB/'hint-evidence.json').write_text(json.dumps(cases,indent=1)+'\n')
