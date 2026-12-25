import json
import borderfit, borderfit2
from borderfit6 import *
R=json.load(open('/Users/civvis/CIVVIS/data/resources.json'))
for k,v in R.items(): borderfit.Y['RESOURCE_'+k.upper()]=sum((v.get('yields') or {}).values())
def cost3(b,q,ce,v):
    p=b[q]; D=dist(q,ce); t=p['t']; k=200*D+v['T'](t); r=p.get('r'); cl=CLS.get(r)
    counts=bool(r) and (v['art'] or cl!='RESOURCECLASS_ARTIFACT')
    if counts: k-=105
    if p.get('w') and not counts: k+=25
    im=p.get('im')
    if im: k+=100 if 'BARB' in im else -5
    if p.get('f') in NW: k-=105
    k-=total(p)
    for n in nb(q):
        a=b.get(n)
        if a is None or a.get('o',-1)!=-1: continue
        if a.get('f') in NW: k-=v.get('nwn',1)
        if dist(n,ce)<=v.get('nr',3) and a.get('r') and (v['art'] or CLS.get(a['r'])!='RESOURCECLASS_ARTIFACT'): k-=1
    return k
def go(nm,v,show=0):
    hit=0; ch=0; M=[]
    for x in C:
        r,t,oc,ce,q,cd,u,b,own=x; k={z:cost3(b,z,ce,v) for z in cd}; m=min(k.values()); hit+=k[q]==m; ch+=sum(z==m for z in k.values())/len(cd)
        if k[q]!=m: M.append((x,k,m))
    print('%-40s %d of %d  %.1f%%  tie %.1f%%'%(nm,hit,len(C),100*hit/len(C),100*ch/len(C))); return M
DBT=lambda t:INF[t]; ZERO=lambda t:0
M2=lambda t:2 if 'MOUNTAIN' in t else INF[t]
LAND=lambda t:{'TERRAIN_COAST':2,'TERRAIN_OCEAN':1}.get(t,1)
FLAT=lambda t:1
OC=lambda t:1 if t=='TERRAIN_COAST' else 0
if __name__=='__main__':
    for a in (0,1):
        for nm,T in (('database terrain',DBT),('no terrain',ZERO),('mountain 2',M2),('coast 1 over the rest',OC)): 
            for nr in (3,5): go('artifacts %d, %s, nudge ring %d'%(a,nm,nr),{'T':T,'art':a,'nr':nr})
    M=go('best',{'T':ZERO,'art':1,'nr':3}); 
    def sig(p): return (p['t'][8:],(p.get('f') or '-').replace('FEATURE_',''),(p.get('r') or '-').replace('RESOURCE_',''),(p.get('im') or '-')[12:],total(p))
    for x,k,m in sorted(M,key=lambda z:z[1][z[0][4]]-z[2]):
        r,t,oc,ce,q,cd,u,b,own=x; e=[z for z in cd if k[z]==m][0]; print(round(k[q]-m),dist(q,ce),sig(b[q]),dist(e,ce),sig(b[e]),'t%d'%t,r[-13:],q,e)
