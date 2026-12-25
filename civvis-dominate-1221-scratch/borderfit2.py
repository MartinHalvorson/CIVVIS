from borderfit import *
def cost2(b,q,ce,v):
    p=b[q]; D=dist(q,ce); k=100*D+INF.get(p['t'],2)*v.get('terrain',1); r=p.get('r'); cl=CLS.get(r)
    counts=bool(r) and cl!='RESOURCECLASS_ARTIFACT' and not(v.get('bonusout',1) and cl=='RESOURCECLASS_BONUS' and D>3) and not(v.get('allout') and D>3)
    if counts: k-=v.get('res',105)
    if p.get('w') and not(v.get('waterres') and counts) and not(v.get('lake') and p.get('lk')): k+=v.get('water',25)
    im=p.get('im')
    if im: k+=100 if 'BARB' in im else v.get('imp',-5)
    if p.get('f') in NW: k-=v.get('nw',105)
    k-=total(p)*v.get('yield',1)
    if v.get('near',1):
        for n in nb(q):
            a=b.get(n)
            if a is None or a.get('o',-1)!=-1: continue
            if a.get('f') in NW: k-=1
            if dist(n,ce)<=v.get('nr',3) and a.get('r') and CLS.get(a['r']) not in v.get('nx',('RESOURCECLASS_BONUS','RESOURCECLASS_ARTIFACT')): k-=1
    return k
def score(C,v,show=False):
    hit=n=0; ch=0
    miss=[]
    for x in C:
        run,t,oc,ce,q,cd,u,b,own=x
        if q not in cd or u: continue
        k={z:cost2(b,z,ce,v) for z in cd}; m=min(k.values()); tie=sum(z==m for z in k.values()); n+=1; hit+=k[q]==m; ch+=(tie/len(cd))
        if k[q]!=m: miss.append((x,k,m))
    return hit,n,ch/n,miss
if __name__=='__main__':
    C=cases([])
    for nm,v in (('bonus counts to ring 3',{}),('no resource counts past ring 3',{'allout':1}),(' + water resource pays no water',{'waterres':1}),(' + lake no water',{'lake':1}),(' + terrain 0',{'terrain':0}),(' + no nudge',{'near':0}),(' + yields 0',{'yield':0}),('water res + terrain 0',{'waterres':1,'terrain':0}),('water res + terrain 0 + no nudge',{'waterres':1,'terrain':0,'near':0})):
        h,n,c0,miss=score(C,v); print('%-34s %d of %d (%.1f%%) chance %.1f%%'%(nm,h,n,100*h/n,100*c0))
    h,n,c0,miss=score(C,{}); D=collections.Counter()
    def sig(p): return (p['t'][8:],(p.get('f') or '-').replace('FEATURE_',''),(p.get('r') or '-').replace('RESOURCE_',''),(p.get('im') or '-')[12:],'own' if p.get('yl') else 'table',total(p))
    for x,k,m in miss:
        run,t,oc,ce,q,cd,u,b,own=x; e=min((z for z in cd if k[z]==m)); D[(dist(q,ce),sig(b[q]),dist(e,ce),sig(b[e]),round(k[q]-m))]+=1
    print(sum(D.values()),'misses'); 
    for k,n in D.most_common(50): print(n,k)
