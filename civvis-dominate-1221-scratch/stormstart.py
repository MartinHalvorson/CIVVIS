import collections
from droughtplots import board
W,H=74,46
def nb(x,y):
    o=y&1; r=[(x+1,y),(x-1,y),(x+(1 if o else 0),y+1),(x-(0 if o else 1),y+1),(x+(1 if o else 0),y-1),(x-(0 if o else 1),y-1)]
    return [(a%W,b) for a,b in r]
def disk(p,r):
    s={p}
    for _ in range(r): s|={q for k in list(s) for q in nb(*k)}
    return s
for run,c4,c5 in (('single-20261224T214233Z',1585,1456),('single-20261224T225040Z',1674,1529)):
    B=board(run,140); t=collections.Counter(p['t'] for p in B.values()); print(run,'seen',len(B),'of',W*H,dict(t))
    oc={k for k,p in B.items() if p['t']=='TERRAIN_OCEAN'}; land={k for k,p in B.items() if not p.get('w')}; water={k for k,p in B.items() if p.get('w')}
    ice={k for k in water if 'ICE' in str(p.get('f') if (p:=B[k]) else '')}
    print(' ocean',len(oc),'real picks from',c4,c5,'| ice on ocean',len(oc&ice),'| rows 0,45:',sum(k[1] in(0,H-1) for k in oc),'rows 1,44:',sum(k[1] in(1,H-2) for k in oc),'| within 2 of land',sum(bool(disk(k,2)&land) for k in oc),'within 1',sum(bool(disk(k,1)&land) for k in oc))
    print(' terrain rows', {y:collections.Counter(B[(x,y)]['t'][8:] for x in range(W) if (x,y) in B).most_common(3) for y in (0,1,2,43,44,45)})
