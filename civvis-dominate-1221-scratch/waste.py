# Per seat: Production lost because a carried leftover met a build too cheap to use it (avoidable by order) and because of item bonuses.
import sys,os,collections,io,contextlib; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
a=sys.argv; sys.argv=a[:1]
with contextlib.redirect_stdout(io.StringIO()): import overflow3
sys.argv=a
from overflow3 import base,norm,rows,H
for x in sys.argv[1:]:
    d,run=x.split('='); B=base(H+run); names={n for n,_ in B}
    Z=collections.defaultdict(lambda: collections.Counter())
    for c,R in rows(d).items():
        if norm(c) not in names: continue
        for i,(t,ad,it,cur,need,ov) in enumerate(R):
            band=(t-1)//25*25; Z[band]['added']+=ad
            if i==0 or not cur>=need>0 or R[i-1][0]!=t-1: continue
            first=abs(cur-ad)<0.06; p=R[i-1][5] if first else 0.0
            lost=cur-need-ov; carried=min(p,lost); Z[band]['carried leftover lost']+=carried; Z[band]['item bonus lost']+=lost-carried; Z[band]['finished']+=1; Z[band]['with a leftover in']+=p>1; Z[band]['some of it lost']+=carried>1
    print(d.split('/')[-1])
    for b in sorted(Z): z=Z[b]; print('  t%d-%d'%(b+1,b+25),{k:round(v) for k,v in z.items()},'%.1f%% + %.1f%%'%(100*z['carried leftover lost']/z['added'],100*z['item bonus lost']/z['added']))
