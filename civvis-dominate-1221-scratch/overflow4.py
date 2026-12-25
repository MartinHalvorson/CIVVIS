import sys,os,collections,random; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch'); sys.argv=sys.argv
import io,contextlib
with contextlib.redirect_stdout(io.StringIO()):
    a=sys.argv; sys.argv=a[:1]; import overflow3; sys.argv=a
from overflow3 import base,norm,rows,H
C=collections.Counter(); M=[]; K=collections.Counter()
for a in sys.argv[1:]:
    d,run=a.split('='); B=base(H+run)
    for c,R in rows(d).items():
        for i,(t,ad,it,cur,need,ov) in enumerate(R):
            if i==0 or not cur>=need>0 or R[i-1][0]!=t-1: continue
            first=abs(cur-ad)<0.06; p=R[i-1][5] if first else 0.0
            bs=[B[k] for k in ((norm(c),t),(norm(c),t-1)) if B.get(k)]
            if len(bs)<2: continue
            e=cur-need; own=ad-p
            def h1(b): return max(0,e-p-max(0,own-b))
            def h2(b):
                m=own/b; before=cur-ad+p; return max(0,(before-need+b) if before>=need else b-(need-before)/m)
            C['n']+=1; C['once, bonus off']+=any(abs(h1(b)-ov)<0.6 for b in bs); C['ours']+=any(abs(h2(b)-ov)<0.6 for b in bs)
            lo,hi=sorted((h1(bs[0]),h1(bs[1])))
            C['once, bonus off, between the two turns']+= lo-0.6<=ov<=hi+0.6
            C['summed logged']+=ov; C['summed once']+=min((h1(b) for b in bs),key=lambda x:abs(x-ov)); C['summed ours']+=min((h2(b) for b in bs),key=lambda x:abs(x-ov))
            ok=lo-0.6<=ov<=hi+0.6; K[it if not ok else 'ok']+=1
            if not ok: M.append((t,c[14:],it,'added',ad,'bases',*bs,'need',need,'cur',cur,'in',p,'ov',ov,'H1',round(h1(bs[0]),1),round(h1(bs[1]),1)))
for k,v in C.items(): print(k,round(v))
print(K.most_common(14)); random.seed(5)
for m in random.sample(M,min(26,len(M))): print(*m)
