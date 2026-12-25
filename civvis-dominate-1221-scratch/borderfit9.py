from borderfit8 import *
for nm,v in (('nr 5',{'T':ZERO,'art':1,'nr':5}),('nr 6',{'T':ZERO,'art':1,'nr':6}),('nr 4',{'T':ZERO,'art':1,'nr':4}),('nr5 coast+1',{'T':OC,'art':1,'nr':5}),('nr5 no wonder nudge',{'T':ZERO,'art':1,'nr':5,'nwn':0}),('nr5 mountain 1',{'T':lambda t:'MOUNTAIN' in t,'art':1,'nr':5}),('nr5 desert+tundra+snow 1',{'T':lambda t:t[8:14] in('DESERT','TUNDRA','SNOW'),'art':1,'nr':5})): M=go(nm,v)
M=go('nr 5',{'T':ZERO,'art':1,'nr':5})
def sig(p): return (p['t'][8:],(p.get('f') or '-').replace('FEATURE_',''),(p.get('r') or '-').replace('RESOURCE_',''),(p.get('im') or '-')[12:],total(p))
for x,k,m in sorted(M,key=lambda z:z[1][z[0][4]]-z[2]):
    r,t,oc,ce,q,cd,u,b,own=x; e=[z for z in cd if k[z]==m][0]; print(round(k[q]-m),dist(q,ce),sig(b[q]),dist(e,ce),sig(b[e]),'t%d'%t,r[-13:],q,e)
