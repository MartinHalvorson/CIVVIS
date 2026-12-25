import re,collections,sys
sys.argv=['x','12.5']; exec(open('wheel3.py').read().split("if __name__")[0])
D=[(g,t,a,x,ev.get(t) or ['-'],row[t],row.get(t-1)) for g,rolls,ev,row in games() for t,(a,x) in sorted(rolls.items()) if row.get(t)]
SL=lambda riv,act:[('FLOOD0',2*riv),('FLOOD1',1.5*riv),('FLOOD2',riv),('ERUPTION0',4*act),('ERUPTION1',2.5*act),('ERUPTION2',1.5*act)]+W
def pred(x,k,riv,act):
    for n,w in SL(riv,act):
        if x<w*k: return n
        x-=w*k
    return '-'
known={'FLOOD0','FLOOD1','FLOOD2','ERUPTION0','ERUPTION1','ERUPTION2','Significant Blizzard','Crippling Blizzard','Gradient Dust Storm','Haboob Dust Storm','Tornado Outbreak','Category-4 Hurricane','Category-5 Hurricane','Major Drought','Withering Drought','Meteor Shower'}
for grp in (('races1','races2'),('std1',)):
    best=[]
    for k10 in range(100,140):
        k=k10/10; ok=n=0; bad=[]
        for g,t,a,x,e,r,q in D:
            if g not in grp or r[8]>0 or r[10]: continue
            real=[z for z in e if z in known]
            if not real: continue
            n+=1; o={pred(x,k,int(r[13])+i,int(r[11])) for i in(0,1)}; o1=pred(x,k,int(r[13]),int(r[11]))
            if real[0] in o: ok+=1
            else: bad.append((g,t,x,o1,real[0],int(r[13]),int(r[11])))
        best.append((ok,n,k,bad))
    best.sort(key=lambda b:-b[0]); print(grp,[(b[0],b[1],b[2]) for b in best[:8]]); print(best[0][3][:12])
print('climate column v wheel size (Online), rivers and volcanoes fixed by game')
for g in ('races1','races2','all1','war1','split6b'):
    print(g,[(int(r[8]),int(r[13]),int(r[11]),int(r[10]),a) for gg,t,a,x,e,r,q in D if gg==g and a not in(2500,5000,1)][:24])
print('turns with a range of 1',[(g,t,int(r[8]),q and int(q[8])) for g,t,a,x,e,r,q in D if a==1][:24])
