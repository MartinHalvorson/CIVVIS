# land tiles a real storm strikes a turn: "Boosted Yield Chance" rolls / fertility rows, on storm-only turns
import re,collections
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
FR={('Hurricane',1):1,('Hurricane',2):2,('Blizzard',1):1,('Blizzard',2):1,('Dust',1):2,('Dust',2):2}
DR={('Hurricane',1):5,('Hurricane',2):8,('Blizzard',1):4,('Blizzard',2):8,('Dust',1):4,('Dust',2):8,('Tornado',2):8}
A=collections.defaultdict(lambda:[0,0,0,0]); B=collections.defaultdict(lambda:[0,0,0,0]); left=collections.Counter()
for g in ('races1','races2','std1','split6b','all1','war1','ally1','guard2'):
    ev=collections.defaultdict(list); fr=collections.Counter(); pr=collections.Counter(); st=[]; L=[l.strip() for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore')]
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        if 'Boosted Yield Chance' in l: fr[int(l.split(', ')[0])]+=1
        if 'Pillage Improvement Chance' in l: pr[int(l.split(', ')[0])]+=1
    for i,l in enumerate(L):
        m=re.match(r'(\d+), (STORM|FLOOD|ERUPTION|DROUGHT|ONEOFF|FLOOD MITIGATED|COASTAL LOWLAND), ',l)
        if m: ev[int(m[1])].append(m[2])
        m=re.match(r'(\d+), STORM, Severity = (\d), ([^,]+), Center',l)
        if m: st.append((int(m[1]),'Dust' if 'Dust' in m[3] else [n for n in ('Hurricane','Blizzard','Tornado') if n in m[3]][0],int(m[2]),i+1<len(L) and 'STORM MOVEMENT' in L[i+1]))
    for t,n,s,mv in st:
        if ev[t]!=['STORM'] or (n,s) not in FR: continue
        a=(B if mv else A)[n,s]; a[0]+=1; a[1]+=pr[t]/DR[n,s]; a[2]+=fr[t]/FR[n,s]; a[3]+=fr[t]>0
for nm,X in (('forming',A),('moving',B)):
    for k,a in sorted(X.items()): print(nm,k,'turns',a[0],'tiles struck %.1f'%(a[1]/a[0]),'with a fertility roll %.2f'%(a[2]/a[0]),'turns touching land',a[3])
