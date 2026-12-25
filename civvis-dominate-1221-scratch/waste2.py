import sys,os,collections,io,contextlib; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
a=sys.argv; sys.argv=a[:1]
with contextlib.redirect_stdout(io.StringIO()): import overflow3
sys.argv=a
from overflow3 import base,norm,rows,H
K=collections.Counter(); P=collections.Counter(); tot=add=0; ex=[]; over=collections.Counter()
for x in sys.argv[1:]:
    d,run=x.split('='); B=base(H+run); names={n for n,_ in B}
    for c,R in rows(d).items():
        if norm(c) not in names: continue
        for i,(t,ad,it,cur,need,ov) in enumerate(R):
            add+=ad
            if i==0 or not cur>=need>0 or R[i-1][0]!=t-1: continue
            first=abs(cur-ad)<0.06; p=R[i-1][5] if first else 0.0; carried=min(p,cur-need-ov)
            if carried<=1: continue
            tot+=carried; k=it if it.startswith('PROJECT') or it.startswith('UNIT') else it.split('_')[0]
            K[k]+=carried; P[R[i-1][2].split('_')[0]+' then '+it.split('_')[0]]+=carried
            b=B.get((norm(c),t)) or 0; over['one turn of plain Production already pays for it' if b>=need else 'needs the leftover']+=carried
            nxt=[r for r in R[i+1:i+6]]; dear=[r for r in nxt if r[5-0]==0 and r[4]>=p+b] 
            over['a build of the next five would have used it all']+=carried*bool([r for r in nxt if r[4]>=p+b])
print('added',round(add),'leftover lost',round(tot))
for C in (K,P,over): print([(k,round(100*v/tot)) for k,v in C.most_common(14)])
