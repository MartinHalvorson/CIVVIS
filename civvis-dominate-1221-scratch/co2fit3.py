from co2 import R
from co2fit2 import L,stock,inc
import math,collections,itertools
K={'COAL_POWER_PLANT':'COAL','FOSSIL_FUEL_POWER_PLANT':'OIL','POWER_PLANT':'URANIUM'}
def pred(p,c,unit,paidf,upos,pw):
    burn=collections.Counter()
    ub=(p if upos=='p' else c)[4]
    for k in L:
        d=ub.get(k,0); paid=min(d,stock(p,k)+inc(p,k)) if paidf else d
        burn[k]=unit(paid)
    ks={K[x] for x in c[5]}
    P=c[2] if pw=='c' else p[2]
    if P>0:
        if len(ks)!=1: return None
        k=ks.pop(); burn[k]+=math.ceil(P/(16 if k=='URANIUM' else 4)-1e-9)
    return 2*sum(L[k]*v for k,v in burn.items())
if __name__=='__main__':
    for (un,u),pf,up,pw in itertools.product((('floor',lambda x:math.floor(x*.5)),('ceil',lambda x:math.ceil(x*.5)),('half',lambda x:x*.5),('none',lambda x:0),('full',lambda x:x)),(True,False),'pc','pc'):
        n=ok=0;err=0;big=collections.Counter()
        for g,t,d,p,c in R:
            if c[2]>0 and len({K[x] for x in c[5]})!=1: continue
            if p[2]>0 and len({K[x] for x in c[5]})!=1: continue
            if d<0 or (d==0 and not c[4] and not p[4] and c[2]==0): continue
            x=pred(p,c,u,pf,up,pw)
            n+=1; ok+=abs(d-x)<1.01; err+=abs(d-x); big[round((d-x))]+=1
        print(un,'paid' if pf else 'demand','units from',up,'power from',pw,n,ok,round(ok/n,3),round(err/n,2),big.most_common(7) if ok/n>.5 else '')
