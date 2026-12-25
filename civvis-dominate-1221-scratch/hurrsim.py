# our hurricane rule on real boards: land tiles struck a moving turn, against the log's 1.57 (Cat 4) and 3.67 (Cat 5)
import random,collections,sys
from droughtplots import board
W,H=74,46
def step(p,d):
    x,y=p; o=y&1
    q={'E':(x+1,y),'W':(x-1,y),'NE':(x+(1 if o else 0),y+1),'NW':(x-(0 if o else 1),y+1),'SE':(x+(1 if o else 0),y-1),'SW':(x-(0 if o else 1),y-1)}[d]
    return (q[0]%W,q[1]) if 0<=q[1]<H else None
def disk(p,r):
    s={p}
    for _ in range(r): s|={q for k in list(s) for d in('E','W','NE','NW','SE','SW') if (q:=step(k,d))}
    return s
def winds(p):
    lat=(p[1]+.5)/H*180-90; a=abs(lat); east=30<=a<60; s='E' if east else 'W'
    lean='N' if (lat>=0)==(a<60) else 'S'; other='S' if lean=='N' else 'N'
    return [q for d in (s,s,lean+s,lean+s,other+s) if (q:=step(p,d))]
def run(B,n=6000,seed=1):
    R=random.Random(seed); land={k for k,p in B.items() if not p.get('w')}; oc=[k for k,p in B.items() if p['t']=='TERRAIN_OCEAN']
    for r,nm in ((1,'Cat 4'),(2,'Cat 5')):
        tot=[0,0]; tiles=[0,0]; touch=[0,0]
        for _ in range(n):
            p=R.choice(oc); struck=set()
            for turn in (0,1):
                m=8; new=set()
                while m>0:
                    w=winds(p)
                    if not w: break
                    p=R.choice(w); m-=2 if p in land else 1; f=disk(p,r)-struck; new|=f; struck|=f
                tot[turn]+=len(new&land); tiles[turn]+=len(new); touch[turn]+=bool(new&land)
        print(nm,'turn 2: land %.2f of %.1f, touching %.2f'%(tot[0]/n,tiles[0]/n,touch[0]/n),'| turn 3: land %.2f of %.1f, touching %.2f'%(tot[1]/n,tiles[1]/n,touch[1]/n))
if __name__=='__main__':
    for g in ('single-20261224T214233Z','single-20261224T225040Z'): B=board(g,140); print(g); run(B)
