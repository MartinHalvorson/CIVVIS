from borderfit2 import *
C=cases([])
def sig(p): return (p['t'][8:],(p.get('f') or '-').replace('FEATURE_',''),(p.get('r') or '-').replace('RESOURCE_',''),(p.get('im') or '-')[12:],'yl' if p.get('yl') else 'tab',total(p),'vis' if p.get('vis') else 'fog')
D=collections.Counter(); R=collections.Counter(); W=collections.Counter()
for run,t,oc,ce,q,cd,u,b,own in C:
    if q not in cd or u: continue
    v={'bonusout':0}; k={z:cost2(b,z,ce,v)+100*dist(z,ce) for z in cd}; m=min(k.values())
    R['all',run[7:]]+=1
    if k[q]==m: continue
    R['miss',run[7:]]+=1; e=min(z for z in cd if k[z]==m); d=dist(q,ce)-dist(e,ce); W[(dist(q,ce),d)]+=1
    D[(d,sig(b[q]),sig(b[e]),k[q]-m)]+=1
print(sorted(W.items()))
for (d,a,e,x),n in sorted(D.items(),key=lambda x:(-x[1],x[0][3]))[:70]: print(n,d,a,e,x)
