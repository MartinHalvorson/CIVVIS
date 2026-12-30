from danger import *
ps={p.stem:json.load(open(p))for p in Path('positions').glob('*.json')}
def close(q):
 s=ps[q['tag']][str(q['t'])+'-'+str(q['uid'])]
 return dist(s,q['origin'],('threats',))<=2
def between(q):
 s=ps[q['tag']][str(q['t'])+'-'+str(q['uid'])]
 a=q['origin'];z=dest(q['m']);d=hexdist(a,z,s['width'])
 return any(hexdist(a,u[1:3],s['width'])<=2 and hexdist(a,u[1:3],s['width'])+hexdist(u[1:3],z,s['width'])==d for u in s['threats']if 'NAVAL'not in u[4]and 'RECON'not in u[4])
if __name__=='__main__':
 for sample in [hs,[q for q in hs if home(q)],[q for q in hs if home(q)and q['verified']],[q for q in hs if q['verified']]]:
  print(len(sample),C.Counter((close(q),q['gone'])for q in sample if q['war']),C.Counter((between(q),q['gone'])for q in sample if q['war']))
 for q in hs:
  if between(q) and q['war'] and nearby(q):
   print(q['tag'][-15:],q['t'],q['uid'],q['name'],q['origin'],dest(q['m']),q['verified'],q['gone'],len(nearby(q)))

