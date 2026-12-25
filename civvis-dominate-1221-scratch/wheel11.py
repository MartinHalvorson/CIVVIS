from wheellib import *
print('degrees from the wheel size, against the CO2 columns')
X=[]
for g,rolls,ev,row in games(('races1','races2')):
    P=place(g); seen=collections.defaultdict(set)
    for t in sorted(set(rolls)|set(P)|set(ev)):
        if t in rolls and t in row and rolls[t][0] not in(2500,5000,1):
            r=row[t]; q=row.get(t-1); b=sum(w for _,w in widths(int(r[13]),int(r[11]),seen,0)); b1=sum(w for _,w in widths(int(r[13]),int(r[11]),seen,1)); d=(rolls[t][0]-b)/(b1-b); X.append((g,t,d,q[2],r[2],q[8]))
        for n,pl,m in P.get(t,[]): seen[n].add((pl,m))
for g,t,d,c0,c1,cl in X: print(g,'t%d d=%.3f  co2 before %d after %d  climate %d  d/co2 %.6f  d*1000/co2after %.4f'%(t,d,c0,c1,cl,d/c0,1000*d/c1))
A=collections.defaultdict(list)
for g in ('races1','races2','std1','war1','all1'):
    rows={}; last=None
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        if re.match(r'\d+, \d+, -?\d+, ',l): c=[float(x) for x in l.split(',') if x.strip()]; rows[int(c[0])]=(int(c[11]),int(c[9]),int(c[12]))
    rl={}
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and 'Volcano' in c[5]: rl.setdefault(int(c[0]),[]).append((c[5],int(c[1]),int(c[2])))
    for t in sorted(rows):
        if t-1 in rows and rows[t][0]!=rows[t-1][0]: A[g].append(('t%d'%t,'%d->%d of %d'%(rows[t-1][0],rows[t][0],rows[t][1]),rl.get(t),rl.get(t+1) and None))
    print(g,'ranges',collections.Counter((a,b) for v in rl.values() for a,b,d in v if a=='Active Volcano Roll').most_common(5)); [print('  ',x) for x in A[g][:8]]
    low=collections.defaultdict(list)
    for t,v in rl.items():
        ks=[a for a,_,_ in v]
        for a,b,d in v:
            if a=='Active Volcano Roll': low['wake' if 'Choose Inactive Volcano Roll' in ks or 'Random Volcano' in ks else 'sleep' if 'Choose Active Volcano Roll' in ks else 'none'].append(d)
    print('   roll values by what followed',{k:(min(v),max(v),len(v)) for k,v in low.items()})
