import csv,sys,statistics as s
from collections import Counter
d=list(csv.DictReader(open(sys.argv[1]+'.csv')))
for k in ['campus','library','education','university','industrialization','chemistry','rocketry','lab','powered_lab','spaceport','grants','oxford_option','oxford_started','oxford','scientific_theory','chem_ready','satellites','nanotechnology','smart_materials']+[k for k in d[0] if k.startswith("PROJECT")]:
 a=[int(r.get(k))for r in d if r.get(k)];print(k,len(a),s.median(a)if a else '-',min(a,default=None),max(a,default=None))
for kind in ['lib','uni','lab']:
 print(kind,[(suffix,sum(int(r.get(kind+suffix)or 0)for r in d))for suffix in ['available','idle','waiting','overlap','paused','short_wait']])
for t in ['100','120','150']:
 print(t,[(k,s.median([round(float(r[k+t]))for r in d if r.get(k+t)]))for k in ('cities','science','techs','campuses','libraries','universities','labs','powered')])
print([(k,sum(int(r.get(k)or 0)for r in d))for k in ['labturns','poweredturns','grantturns']])
for k in ['education','campus','university','chemistry','lab']:
 partner={'education':'university','campus':'library','university':'chemistry','chemistry':'lab','lab':'powered_lab'}[k]
 a=[int(r[partner])-int(r[k]) for r in d if r.get(partner)and r.get(k)]
 print(k,partner,len(a),s.median(a)if a else None)
