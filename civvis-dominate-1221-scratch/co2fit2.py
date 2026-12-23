from co2 import R
import collections,math
L={'COAL':3.28,'OIL':1.96,'URANIUM':0.768}
def stock(b,k):
    s=b[6]; 
    if isinstance(s,dict): 
        v=s.get('RESOURCE_'+k); return v if isinstance(v,(int,float)) else 0
    if isinstance(s,list):
        for x in s:
            if x.get('type')=='RESOURCE_'+k: return x.get('amount') or 0
    return 0
def inc(b,k): return (b[7] or {}).get('RESOURCE_'+k,0) or 0
def pred(p,c,speed,rnd,joint=False):
    tot=0; burn={}
    pl=c[5]
    for k in L:
        d=p[4].get(k,0); paid=min(d,stock(p,k)+inc(p,k)); burn[k]=(math.ceil(paid*.5) if rnd else paid*.5)
    # power: only empires with one kind of plant
    kinds={x for x in pl}
    if c[2]>0:
        k={'COAL_POWER_PLANT':'COAL','FOSSIL_FUEL_POWER_PLANT':'OIL','POWER_PLANT':'URANIUM'}
        ks={k[x] for x in kinds}
        if len(ks)!=1: return None
        k=ks.pop(); burn[k]+=math.ceil(c[2]/(16 if k=='URANIUM' else 4)-1e-9)
    return speed*sum(L[k]*v for k,v in burn.items())
for name,sp,rnd in(('engine now',1,False),('doubled',2,False),('doubled, whole lumps',2,True)):
    n=ok=0;err=0;big=collections.Counter()
    for g,t,d,p,c in R:
        x=pred(p,c,sp,rnd)
        if x is None or d<0 or (d==0 and x==0): continue
        n+=1; ok+=abs(d-x)<1.01; err+=abs(d-x)
        if abs(d-x)>=1.01: big[round((d-x))]+=1
    print(name,'turns',n,'within rounding',ok,round(ok/n,3),'mean miss',round(err/n,2),big.most_common(12))
bad=[]
for g,t,d,p,c in R:
    x=pred(p,c,2,True)
    if x is None or d<0 or abs(d-x)<1.01: continue
    bad.append((g,t,d,round(x,1),'units',p[4],c[4],'power',p[2],c[2],c[3],dict(c[5]),'coal',stock(p,'COAL'),inc(p,'COAL'),stock(c,'COAL'),'oil',stock(p,'OIL'),inc(p,'OIL'),stock(c,'OIL')))
import random; random.seed(2); print(len(bad)); [print(*b) for b in random.sample(bad,min(28,len(bad)))]
