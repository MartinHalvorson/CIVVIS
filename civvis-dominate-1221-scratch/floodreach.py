import re,collections,json
from droughtplots import board,ring
C={'single-20261224T214233Z':'races1','single-20261224T225040Z':'races2'}
FP=('FEATURE_FLOODPLAINS','FEATURE_FLOODPLAINS_GRASSLAND','FEATURE_FLOODPLAINS_PLAINS')
FOOD={'FEATURE_FLOODPLAINS':((.25,.3,.45),(0,.15,.25)),'FEATURE_FLOODPLAINS_GRASSLAND':((.15,.25,.4),(0,.3,.4)),'FEATURE_FLOODPLAINS_PLAINS':((.3,.45,.6),(0,.1,.15))}
def dist(a,b,W=74):
    def cu(x,y): return x-(y-(y&1))//2,y
    r=99
    for s in(-W,0,W):
        q1,r1=cu(*a);q2,r2=cu(b[0]+s,b[1]);dq,dr=q1-q2,r1-r2;r=min(r,(abs(dq)+abs(dr)+abs(dq+dr))//2)
    return r
for run,g in C.items():
    B=board(run,131); F={k for k in B if B[k].get('f') in FP}; print(g,'floodplain plots',len(F))
    comp=[];left=set(F)
    while left:
        s=[left.pop()];c=set(s)
        while s:
            for q in ring(*s.pop()):
                if q in left: left.discard(q);c.add(q);s.append(q)
        comp.append(c)
    print('  connected groups',len(comp),sorted(map(len,comp)))
    names=collections.defaultdict(set); hit=collections.defaultdict(set); got=collections.defaultdict(lambda:[0,0.0,0.0,0.0]); L=[l.strip() for l in open('disasterlogs/%s/Game_RandomEvents.csv'%g,errors='ignore')]; pend=[]
    for l in L:
        m=re.match(r'(\d+), ENHANCED TILES, At plot: ([\d,]*)',l)
        if m: pend=[int(p) for p in m[2].split(',') if p]; continue
        m=re.match(r'(\d+), FLOOD(?: MITIGATED)?, Severity = (\d), ([^,]+), Floodplain at: \((\d+) - (\d+)\)(.*)',l)
        if m:
            c=(int(m[4]),int(m[5])); sev=int(m[2]); names[m[3]].add(c)
            for p in pend: hit[m[3]].add((p%74,p//74))
            k=min(comp,key=lambda K:min(dist(c,z) for z in K)); fa=re.search(r'Fertility Added = (\d+)',l)
            if fa and 'MITIG' not in l:
                a=got[sev]; a[0]+=1; a[1]+=int(fa[1])
                a[2]+=sum(FOOD[B[z]['f']][0][sev]+FOOD[B[z]['f']][1][sev] for z in k)
                near=[z for z in k if dist(z,c)<=(2,3,4)[sev]]; a[3]+=sum(FOOD[B[z]['f']][0][sev]+FOOD[B[z]['f']][1][sev] for z in near)
        pend=[]
    for s in sorted(got): print('  severity %d: floods %d fertility %d, whole group would give %.0f, our reach %.0f'%((s,got[s][0])+tuple(got[s][1:])))
    g2=collections.Counter()
    for n in names: g2[tuple(sorted({i for i,K in enumerate(comp) if any(min(dist(c,z) for z in K)==0 for c in names[n]|hit[n])}))]+=1
    for n in list(names)[:20]: print('   ',n,'centres',sorted(names[n]),'plots hit',len(hit[n]),'span',max([dist(a,b) for a in hit[n] for b in hit[n]] or [0]),'groups',sorted({(i,len(K)) for i,K in enumerate(comp) if (names[n]|hit[n])&K}))
