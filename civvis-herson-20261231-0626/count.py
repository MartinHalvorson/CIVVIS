import csv,collections,statistics as st
def read(name):
 return list(csv.DictReader(open(name+'.csv')))
for g in ('dev','check'):
 data=read(g)
 print(g,'science victories',collections.Counter(r['victory']for r in data if r['outcome']=='win'))
 for k in ['observed','labturns','poweredturns','grantturns','oxford_started','oxford','oxford_option','chemistry','rocketry','lab','powered_lab','spaceport']+[k for k in data[0] if k.startswith('PROJECT')]:
  v=[int(r[k]) for r in data if r.get(k)]
  print(k,len(v),sum(v)if 'turns'in k or k=='observed'else st.median(v)if v else 0)
 print('no power info',sum((not z['power']or 'fully_powered'not in z['power'])for r in data for s in __import__('reduce').load(r['tag'])['states']for z in s['cities'] if z['has'][2]))
 matched=[q for q in read('lights-'+g)if int(q['matched'])]
 def diff(q):return float(q['lab_on'])-float(q['lab_off'])
 print('pairs',len(matched),len({q['tag'] for q in matched}),min(map(diff,matched)),st.median(map(diff,matched)),sum(diff(q)>0 for q in matched),sum(diff(q)>=5 for q in matched))
