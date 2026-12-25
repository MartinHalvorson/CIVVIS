from borderfit2 import *
C=cases([]); best=[]
import itertools
def total2(p): return total(p)
for res,wat,ter,near,bo,imp in itertools.product((0,20,40,60,105),(0,10,25,50),(0,1,2),(0,1),(0,1),(-5,)):
    v={'res':res,'water':wat,'terrain':ter,'near':near,'bonusout':bo}
    # a ring always wins: price it at 200
    hit=n=0; ch=0
    for run,t,oc,ce,q,cd,u,b,own in C:
        if q not in cd or u: continue
        k={z:cost2(b,z,ce,v)+100*dist(z,ce) for z in cd}; m=min(k.values()); n+=1; hit+=k[q]==m; ch+=sum(z==m for z in k.values())/len(cd)
    best.append((hit,round(100*ch/n,1),res,wat,ter,near,bo))
print(n); print('hit chance res water terrain nudge bonus-only-to-3')
for x in sorted(best,reverse=True)[:14]: print(x)
