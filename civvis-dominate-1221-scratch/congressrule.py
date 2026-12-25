import sys; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
import io,contextlib,os
s=open('/Users/civvis/civvis-dominate-1221-scratch/congressdraw.py').read().replace("if not os.path.exists(G+g+'/World_Congress.csv'): continue","if not os.path.exists(G+g+'/World_Congress.csv') or not os.path.exists(G+g+'/RandCalls.csv'): continue")
open('/Users/civvis/civvis-dominate-1221-scratch/congressdraw.py','w').write(s)
from congressdraw import EV,R
ERA=['ERA_ANCIENT','ERA_CLASSICAL','ERA_MEDIEVAL','ERA_RENAISSANCE','ERA_INDUSTRIAL','ERA_MODERN','ERA_ATOMIC','ERA_INFORMATION','ERA_FUTURE']
def pool(era): return [r[0][7:] for r in R if r[0]!='WC_RES_DIPLOVICTORY' and (r[1] is None or ERA.index(r[1])<=era) and (r[2] is None or ERA.index(r[2])>=era)]
print({e:len(pool(e)) for e in range(2,9)})
seen=set()
for g,(D,S) in EV.items():
    ts=list(S)
    for t,dr in D.items():
        dr=[d for d in dr if d[0]>1]; n=dr[0][0]
        if (n,)+tuple(d[1] for d in dr) in seen: continue
        seen.add((n,)+tuple(d[1] for d in dr))
        sat=[x[7:] for x in S.get(t,[]) if x!='WC_RES_DIPLOVICTORY']; prev=[x for x in ts if x<t]; last=[x[7:] for x in S[prev[-1]]] if prev else None
        for e in (2,3,4,5,6,7,8):
            L=pool(e)
            if len(L)!=n: continue
            M=list(L); got=[M.pop(i) if i<len(M) else '?' for _,i in dr]
            print(g,t,'era',e,'drawn',['*'+x if last and x in last else x for x in got],'sat',[('d%d'%(got.index(x)+1) if x in got else x) for x in sat],'last',last)
