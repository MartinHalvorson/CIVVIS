# may a storm strike a tile it already covered this turn (or on an earlier turn)? reads ENHANCED TILES beside STORM MOVEMENT
import re,os,collections
G='/Users/civvis/civvis-dominate-1221-scratch/disasterlogs/'
HEX={('Hurricane',1):7,('Hurricane',2):19,('Blizzard',1):7,('Blizzard',2):19,('Dust',1):3,('Dust',2):7,('Tornado',2):3,('Tornado',1):1}
def nb(p,w):
    x,y=p%w,p//w; o=y&1
    d=[(1,0),(-1,0)]+([(0,1),(1,1),(0,-1),(1,-1)] if o else [(-1,1),(0,1),(-1,-1),(0,-1)])   # E W NW NE SW SE
    return [((x+a)%w+(y+b)*w) for a,b in d if y+b>=0]
def foot(p,n,w):
    x,y=p%w,p//w; o=y&1
    if n==1: return {p}
    if n==3: return {p,(x-1+o)%w+(y+1)*w,(x+o)%w+(y+1)*w}
    s={p}|set(nb(p,w))
    if n==19: s|={q for r in list(s) for q in nb(r,w)}
    return s
tot=collections.Counter(); by=collections.defaultdict(collections.Counter)
for g in sorted(os.listdir(G)):
    L=[l.strip() for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore')]
    W=None
    v=collections.Counter()
    for a,b in zip(L,L[1:]):
        m=re.search(r'STORM, Severity.*Center at: \((\d+) - (\d+)\)',a); k=re.match(r'\d+, STORM MOVEMENT, ([\d,]+)',b)
        if m and k:
            P=[int(i) for i in k[1].strip(',').split(',')]; x,y=int(m[1]),int(m[2])
            if y and (P[-1]-x)%y==0: v[(P[-1]-x)//y]+=1
    if not v: continue
    W=v.most_common(1)[0][0]; pend=[]; last={}
    for i,l in enumerate(L):
        m=re.match(r'(\d+), ENHANCED TILES, At plot: (\d+), ([\d,]*)',l)
        if m: pend.append((int(m[2]),[int(i) for i in m[3].strip(',').split(',') if i])); continue
        m=re.match(r'(\d+), STORM, Severity = (\d), ([^,]+), Center',l)
        if m:
            k=L[i+1] if i+1<len(L) else ''; q=re.match(r'\d+, STORM MOVEMENT, ([\d,]+)',k)
            if q:
                P=[int(j) for j in q[1].strip(',').split(',')]; name=[n for n in ('Hurricane','Blizzard','Dust','Tornado','Haboob') if n in m[3]]; name='Dust' if 'Dust' in m[3] else name[0]; n=HEX[name,int(m[2])]
                e=dict(pend); cov=set()
                for c in P:
                    F=foot(c,n,W)
                    for t in e.get(c,[]):
                        tot['new' if t in F-cov else 'again' if t in F else 'outside']+=1
                    by[name,int(m[2])]['enh']+=len(e.get(c,[])); by[name,int(m[2])]['new']+=len(F-cov); by[name,int(m[2])]['all']+=len(F); cov|=F
                by[name,int(m[2])]['turns']+=1
        if not l.split(', ')[1:2]==['ENHANCED TILES']: pend=[] if re.match(r'\d+, (STORM,|FLOOD|ERUPTION|DROUGHT)',l) else pend
print(dict(tot))
for k,v in sorted(by.items()): print(k,dict(v))
