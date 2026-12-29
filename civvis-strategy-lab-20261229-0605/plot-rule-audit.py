from pairs import LAB
import sys,json,collections as C,statistics as S
def fits(a):
 p=a['receipt']
 names={tuple(r[0]):r[3] for r in p['city']['idle']}
 assert all(tuple(k) in names for k,y,o in a['spare'])
 seats=[(k,y,o) for k,y,o in a['spare'] if names[tuple(k)] not in ('IMPROVEMENT_NATIONAL_PARK','IMPROVEMENT_NAZCA_LINE')]
 food,prod,*other=p['yields']
 return not any(other)and not p['resource'] and (food,prod) in ((1,2),(2,2),(1,3)) and len(seats)>=2 and any(o==0 for k,y,o in seats)
if __name__=='__main__':
 for source in sys.argv[1:]:
  a=json.load((LAB/f'plots-check-{source}.json').open())
  r=[q for q in a if fits(q)]
  print(source,len(r),'eligible out of',len(a),'games',len({q['tag']for q in r}),'used10',sum(bool(q['receipt']['worked']) for q in r),'price',sum(q['receipt']['price']for q in r),'lost',sum(q['receipt']['price']for q in r if not q['receipt']['worked']))
  print(C.Counter(tuple(q['receipt']['yields'][:2])for q in r))
  for v in r:
   t=v['receipt']['t']
   if v['receipt']['worked'] or v['tag'].endswith('29T042750Z'):
    print(v['tag'][-16:],t,v['receipt']['city']['name'],len(v['receipt']['worked']),len(v['assigned']),v['receipt']['price'])
