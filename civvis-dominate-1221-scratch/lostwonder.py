import sys,os,collections,io,contextlib; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
a=sys.argv; sys.argv=a[:1]
with contextlib.redirect_stdout(io.StringIO()): import overflow3
sys.argv=a
from overflow3 import base,norm,rows,H
for x in sys.argv[1:]:
    d,run=x.split('='); B=base(H+run)
    for c,R in rows(d).items():
        for i in range(1,len(R)-1):
            t,ad,it,cur,need,ov=R[i]; n=R[i+1]
            if n[2]!=it and cur<need and n[0]-t<=3:   # work stopped unfinished
                b=[B.get((norm(c),q)) for q in range(t,n[0]+2)]
                own=(b[-2] or b[-1] or 0)
                extra=n[1]-own if own else None
                if n[0]>t+1 or (extra and extra>1.6*max(own,1)): print(t,c[14:],it[:32],'%s/%s'%(cur,need),'gap',n[0]-t-1,'| next',n[2][:30],'added',n[1],'of',n[4],'left',n[5],'| base',b,'| extra',extra and round(extra), 'ratio %.2f'%(extra/cur) if extra else '')
