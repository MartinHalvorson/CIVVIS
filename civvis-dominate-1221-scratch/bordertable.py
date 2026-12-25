# bordertable.py: the rows of docs/FIDELITY.md "Which tile a city's borders take next", every one with the corrected yields
from borderfit8 import *
import borderfit8
def c4(b,q,ce,v):
    p=b[q]; r=p.get('r'); cl=CLS.get(r); k=v['ring']*dist(q,ce)+(INF[p['t']] if v['terr'] else 0)
    if r: k-=105
    if p.get('w') and not(v['sea'] and r): k+=25
    im=p.get('im')
    if im: k+=100 if 'BARB' in im else -5
    if p.get('f') in NW: k-=105
    if not(v['ice'] and p.get('f')=='FEATURE_ICE'): k-=total(p)
    for n in nb(q):
        a=b.get(n)
        if a is None or a.get('o',-1)!=-1: continue
        if a.get('f') in NW: k-=1
        if dist(n,ce)<=v['nr'] and a.get('r') and (v['bonus'] or CLS.get(a['r']) not in('RESOURCECLASS_BONUS','RESOURCECLASS_ARTIFACT')): k-=1
    return k
v=dict(ring=100,terr=1,sea=0,ice=0,nr=3,bonus=0)
for nm,u in (('engine had',{}),('ring 200',{'ring':200}),('sea resource',{'sea':1}),('bonus neighbours',{'bonus':1}),('no terrain',{'terr':0}),('to ring 5',{'nr':5}),('ice',{'ice':1})):
    v.update(u); hit=0; ch=0
    for x in C:
        r,t,oc,ce,q,cd,_,b,own=x; k={z:c4(b,z,ce,v) for z in cd}; m=min(k.values()); hit+=k[q]==m; ch+=sum(z==m for z in k.values())/len(cd)
    print('%-20s %d  %.1f%%  %.1f%%'%(nm,hit,100*hit/len(C),100*ch/len(C)))
