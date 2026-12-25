# per-event disaster table of a simulator log with DZ lines. dzsim.py LOG…
import re,sys,collections
N={'hurricane':('Category-4 Hurricane','Category-5 Hurricane'),'tornado':('Tornado Family','Tornado Outbreak'),'blizzard':('Significant Blizzard','Crippling Blizzard'),'dust_storm':('Gradient Dust Storm','Haboob Dust Storm')}
T=[]
for f in sys.argv[1:]:
    S=collections.defaultdict(collections.Counter); cur={}; fire=collections.Counter()
    for l in open(f,errors='ignore'):
        m=re.match(r'DZ ThreadId\((\d+)\) (\S+)(.*)',l)
        if not m: continue
        th,w,rest=m.groups()
        if w=='E':
            c=rest.split(); sev=int(c[1]); k=(N[c[0]][min(sev,1)],sev) if c[0] in N else (c[0],sev); cur[th]=k; S[k]['events']+=1
        elif th in cur:
            S[cur[th]][w]+=int(rest or 1)
    T.append(S)
K=sorted(set().union(*T))
print('%-24s'%'class sev'+''.join(' | %6s %5s %5s %5s %5s'%('events','tiles','pop','units','fert') for _ in T))
for k in K: print('%-24s'%('%s %d'%k)+''.join(' | %6d %5.2f %5.2f %5.2f %5.2f'%((s[k]['events'],)+tuple(s[k][w]/max(1,s[k]['events']) for w in 'TPUF')) for s in T))
print('citizens a game',[round(sum(s[k]['P'] for k in s)/24,1) for s in T])
