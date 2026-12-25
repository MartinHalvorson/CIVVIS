# A city without a build: is each turn's Production banked for the next build? And what does a lost Wonder give back?
import sys,os,collections,io,contextlib,json; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
a=sys.argv; sys.argv=a[:1]
with contextlib.redirect_stdout(io.StringIO()): import overflow3
sys.argv=a
from overflow3 import base,norm,rows,H
WON=set('APADANA CHICHEN_ITZA MACHU_PICCHU HAGIA_SOPHIA MEENAKSHI_TEMPLE KILWA_KISIWANI OXFORD_UNIVERSITY STATUE_LIBERTY ANGKOR_WAT ETEMENANKI TAJ_MAHAL PYRAMIDS ORACLE'.split())
for x in sys.argv[1:]:
    d,run=x.split('='); B=base(H+run) if run else {}
    for c,R in rows(d).items():
        for i in range(1,len(R)-1):
            t,ad,it,cur,need,ov=R[i]; n=R[i+1]; gap=n[0]-t-1
            if gap<1: continue
            f=R[i+2] if i+2<len(R) and R[i+2][0]==n[0]+1 else None
            b=[B.get((norm(c),q)) for q in range(t+1,n[0]+1)]
            own=sum(b) if all(b) else None; half=cur/2 if cur<need and it.replace('BUILDING_','') in WON else 0
            carry=(ov if cur>=need else 0)
            est=(own or 0)+half+carry
            print(('MAJOR ' if own else 'minor '),t,c[14:],it[:30],'%s/%s left %s'%(cur,need,ov),'gap',gap,'| next',n[2][:26],'added',n[1],'left',n[5],'| own turns',b if own else '', '| next turn adds',f and f[1],'| predicted' if own else '',round(est) if own else '', '' if not own else 'OK' if abs(est-n[1])<=0.06*n[1]+2 else 'off')
