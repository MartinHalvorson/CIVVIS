from co2 import R
import collections,math
on=[r for r in R if r[2]>=0]
FU={'COAL':3.28,'OIL':1.96,'URANIUM':0.768}
# units only
z=collections.Counter()
for g,t,d,p,c in on:
    if p[2]==0 and c[2]==0 and not p[5] and p[4]==c[4] and p[4] and set(p[4])<= {'COAL','OIL'}: z[(tuple(sorted(p[4].items())),d)]+=1
print('units only, steady'); 
for k,v in sorted(z.items()): print(v,k,'2x full =',round(2*sum(FU[a]*b for a,b in k[0]),1))
# plants: coal only
z=collections.Counter(); Z=collections.defaultdict(collections.Counter)
for g,t,d,p,c in on:
    if p[5] and set(p[5])=={'COAL_POWER_PLANT'} and p[4]==c[4] and set(p[4])<={'COAL'} and p[2]==c[2] and p[2]>0:
        rest=d-6.56*p[4].get('COAL',0)
        Z[(p[2],p[3])][round(rest/6.56,1)]+=1
print('coal plants, steady: (power, cities) -> lumps burnt at 6.56 each | pooled ceil')
for k,v in sorted(Z.items()): print(k,dict(v),'ceil',math.ceil(k[0]/4))
