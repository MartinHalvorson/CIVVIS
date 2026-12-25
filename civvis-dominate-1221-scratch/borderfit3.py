from borderfit2 import *
C=cases([]); best=[]
for res in (0,50,80,90,95,99,100,101,102,103,104,105):
    for bo in (0,1):
        h,n,c0,_=score(C,{'res':res,'bonusout':bo}); best.append((h,res,bo,round(100*c0,1)))
print(n); [print(x) for x in sorted(best,reverse=True)[:12]]
# does a resource one ring out ever beat a plain plot of the nearer ring?
T=collections.Counter()
for run,t,oc,ce,q,cd,u,b,own in C:
    if q not in cd or u: continue
    r=min(dist(z,ce) for z in cd); far=[z for z in cd if dist(z,ce)==r+1 and b[z].get('r') and CLS.get(b[z]['r'])!='RESOURCECLASS_ARTIFACT']; near=[z for z in cd if dist(z,ce)==r and not b[z].get('r')]
    nr=[z for z in cd if dist(z,ce)==r and b[z].get('r')]
    if far and not nr: T[(r,'took ring +%d'%(dist(q,ce)-r),'resource' if q in far else 'plain')]+=1
print(sorted(T.items()))
