from machine import *
import statistics as st
def issues(case):
 s=load(case['tag'])
 rows=s['states']; d={x['turn']:x for x in rows}
 for x in rows:
  t=x['turn']
  for c in x['cities']:
   p=c['power']or{}
   has=c['has'][2];lit=p.get('fully_powered');active=p.get('fully_powered_by_active_project')
   if not active and c['head']!='PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE':continue
   prior=next((j for j in d.get(t-1,{}).get('cities',[])if j['xy']==c['xy']),{})
   later=next((j for j in d.get(t+1,{}).get('cities',[])if j['xy']==c['xy']),{})
   yield (case['tag'],t,c['name'],c['head'],has,lit,active,c['left'],p.get('required'),(p.get('free')or 0)+(p.get('temporary')or 0),prior.get('head'),later.get('head'),(later.get('power')or{}).get('fully_powered'))
if __name__=='__main__':
 a=[z for c in group('dev') for z in issues(c)];print(len(a),len(set(r[0] for r in a)),collections.Counter((r[4:7])for r in a).most_common(8));print('switch',sum(r[7]>1 and r[-2]!=r[3] for r in a))
 for z in a[::max(1,len(a)//6)]:print(z)
