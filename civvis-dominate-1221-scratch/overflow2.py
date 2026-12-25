# Which rule gives the logged overflow? e = excess, p = overflow brought in from the item before.
import sys,collections; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from overflow import rows
T=collections.Counter(); ex=collections.defaultdict(list); D=collections.Counter()
for d in sys.argv[1:]:
    for c,R in rows(d).items():
        for i,(t,a,it,cur,need,ov) in enumerate(R):
            if i==0 or not (cur>=need>0): continue
            pt,pa,pit,pcur,pneed,pov=R[i-1]
            first=abs(cur-a)<0.06
            if pt!=t-1: continue
            e=cur-need; p=pov if first else 0.0
            kind=('carried in' if p>0 else 'nothing carried')
            near=lambda x: abs(max(0,x)-ov)<0.16
            T[kind,'n']+=1
            T[kind,'keep all: e']+=near(e); T[kind,'once only: e-p']+=near(e-p)
            if near(e-p): lab='exact'
            elif ov==0: lab='logged 0, rule says more'
            elif ov<e-p: lab='logged less'
            else: lab='logged more'
            D[kind,it.split('_')[0],lab]+=1
            if lab!='exact': ex[lab].append((t,c[14:],it,'added',a,'cur',cur,'need',need,'in',p,'ov',ov,'rule',round(max(0,e-p),1),'miss',round(max(0,e-p)-ov,1)))
for k,v in sorted(T.items()): print(k,v)
for k,v in sorted(D.items()): print('  ',k,v)
import random; random.seed(2)
for l,x in ex.items():
    print(l,len(x)); 
    for e in random.sample(x,min(14,len(x))): print('    ',*e)
