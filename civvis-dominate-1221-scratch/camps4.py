import sys,csv,collections,statistics as st
B='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
clock={'NAVAL':5,'MELEE':7,'CAVALRY':12}
gaps=collections.defaultdict(collections.Counter); first=collections.defaultdict(collections.Counter); fits=collections.Counter(); scoutgap=[]; raids=[]; rolls=collections.Counter()
for d in sys.argv[1:]:
    camps=[]
    for r in csv.reader(open(B+d+'/Barbarians.csv'),skipinitialspace=True):
        if len(r)==4 and '-' in r[3]: camps.append((int(r[0]),r[1].replace('LOC_BARBARIAN_','').split('_')[0],r[3]))
    U=collections.defaultdict(list); order=collections.defaultdict(list)
    for r in csv.reader(open(B+d+'/Barbarians_Units.csv'),skipinitialspace=True):
        if r and r[0].isdigit(): U[int(r[1])].append((int(r[0]),r[2].replace('LOC_UNIT_','').replace('_NAME','').lower())); order[int(r[0])].append((int(r[1]),r[2]))
    R=collections.defaultdict(list); T=collections.defaultdict(list)
    for r in csv.reader(open(B+d+'/RandCalls.csv'),skipinitialspace=True):
        if len(r)>=6 and r[5]=='Barbarian Ranged unit roll': R[int(r[0])].append(int(r[2]))
        if len(r)>=6 and r[5].startswith('Barb'): T[int(r[0])].append((r[5][10:22],int(r[1]),int(r[2])))
    print('==',d,len(camps),'camps',sum(map(len,R.values())),'ranged rolls')
    for i,(t,k,p) in enumerate(camps):
        u=[x for x in U[i] if x[0]>t]; s=[a for a,b in u if b=='scout' or 'ranger' in b or 'skirm' in b or 'spec' in b]; f=[a for a,b in u if a not in s]
        if f: first[k][f[0]-t]+=1
        last=t-1
        run=[]
        for a in f:
            g=a-last; gaps[k][g]+=1; last=a
        scoutgap+= [(k,b-a) for a,b in zip([t]+s,s)]
        # raids: consecutive one-a-turn runs
        j=0
        while j<len(f):
            m=j
            while m+1<len(f) and f[m+1]-f[m]==1: m+=1
            if m>j: raids.append((d,i,k,'camp t%d'%t,'from t%d'%f[j],[b for a,b in u if f[j]<=a<=f[m] and a in f],'scouts',s,'next',f[m+1]-f[m] if m+1<len(f) else None))
            j=m+1
    for t in sorted(T): 
        if t<=30 and d in('races1','std1'): print('t%d'%t,T[t])
print('first soldier after the camp appears',{k:sorted(v.items()) for k,v in first.items()})
print('gaps',{k:v.most_common(12) for k,v in gaps.items()})
print('scout gaps',sorted(scoutgap))
for r in raids: print(*r)
