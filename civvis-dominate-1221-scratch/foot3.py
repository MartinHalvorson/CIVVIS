# offsets (from the step's own centre) of the plots a storm step enriched
import re,collections
from wheellib import G
off=collections.defaultdict(collections.Counter); n=collections.Counter()
def name(dx,dy,odd):
    if dx==dy==0: return 'C'
    if dy==0: return {1:'E',-1:'W'}.get(dx,'far')
    if abs(dy)==1:
        e=1 if odd else 0
        if dx==e: return 'NE' if dy>0 else 'SE'
        if dx==e-1: return 'NW' if dy>0 else 'SW'
    return 'far'
for g in ('all1','races1','races2','split6b','std1','war1'):
    pend=[]
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        l=l.strip(); m=re.match(r'\d+, ENHANCED TILES, At plot: ([\d, ]*)',l)
        if m: pend.append([int(p) for p in m[1].split(',') if p]); continue
        m=re.match(r'\d+, STORM, Severity = \d, ([^,]+), Center at: \((\d+) - (\d+)\).*Fertility Added = (\d+)',l)
        if m:
            nm=m[1]; tot=int(m[4]); first=(pend[:],int(m[2]),int(m[3]),tot); pend=[]; continue
        m=re.match(r'\d+, STORM MOVEMENT, ([\d,]+)',l)
        if m:
            path=[int(p) for p in m[1].split(',') if p]; L=first[0]
            for k in L:
                if k and k[0] in path:
                    c=k[0]
                    for p in k[1:] if k.count(c)>1 or True else k:
                        off[nm][name((p%74-c%74+37)%74-37,p//74-c//74,(c//74)&1)]+=1
                    n[nm]+=1
        else: pend=[]
for k in off: print(k,n[k],dict(off[k].most_common()))
