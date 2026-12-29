import json,pathlib,os,sys,collections
root=pathlib.Path(os.environ['LAB']); d=root/sys.argv[1]
cases=collections.Counter();diff=collections.Counter();delta=collections.Counter()
for p in sorted(d.glob('*.json')):
 r=json.load(p.open());a,b=r['reads'][0]['arms'];x,y=(v['payload']['orders'] for v in [a,b])
 cases[r['purpose']]+=1
 if x!=y:
  diff[r['purpose']]+=1
  before=[(z['kind'],z.get('verb')) for z in x if z not in y];after=[(z['kind'],z.get('verb')) for z in y if z not in x]
  delta[repr(before)+' -> '+repr(after)]+=1
 else:
  if r['purpose']=='civic':print('no change',r['tag'],r['turn'],[z.get('verb') for z in x if z['kind']=='civic'])
print(cases,diff,delta.most_common(4))
