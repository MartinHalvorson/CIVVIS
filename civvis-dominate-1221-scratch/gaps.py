import sys,os,collections,io,contextlib; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
a=sys.argv; sys.argv=a[:1]
with contextlib.redirect_stdout(io.StringIO()): import overflow3
sys.argv=a
from overflow3 import base,norm,rows,H
for x in sys.argv[1:]:
    d,run=x.split('='); B=base(H+run); by=rows(d); have={(norm(c),r[0]):r for c,R in by.items() for r in R}
    tot=lost=n=0; band=collections.Counter(); bn=collections.Counter(); after=collections.Counter(); ex=[]; last=max(t for _,t in have)
    first={}
    for (c,t) in B: first[c]=min(first.get(c,999),t)
    for (c,t),b in sorted(B.items(),key=lambda z:z[0][1]):
        if t<=first[c] or t>last: continue
        n+=1; tot+=b; bn[(t-1)//25*25+1]+=b
        if (c,t) not in have:
            lost+=b; band[(t-1)//25*25+1]+=b; p=have.get((c,t-1)); 
            kind='no row before either' if p is None else ('finished '+p[2].split('_')[0]) if p[3]>=p[4] else 'mid-build '+p[2]
            after[kind]+=1; nx=have.get((c,t+1)); ex.append((t,c,b,kind,p and p[2],'next',nx and (nx[2],nx[1])))
    print(d.split('/')[-1],'city-turns',n,'without a row',len(ex),'production %.0f of %.0f = %.1f%%'%(lost,tot,100*lost/tot)); print('  by stage',{k:'%.1f%%'%(100*band[k]/bn[k]) for k in sorted(bn)}); print('  ',after.most_common(12))
    import random; random.seed(1)
    for e in random.sample(ex,min(22,len(ex))): print('    ',*e)
