from wheellib import *
W=74
NW={'split6b':('V',70),'all1':('E',65),'war1':('E',65)}
tot=collections.Counter()
for g in ('races1','races2','std1','split6b','all1','war1'):
    row={};P=place(g);seen=collections.defaultdict(set);R={};ev=collections.defaultdict(list);lab=collections.defaultdict(list)
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        if re.match(r'\d+, \d+, -?\d+, ',l): c=[float(x) for x in l.split(',') if x.strip()]; row[int(c[0])]=c
        k=[z.strip() for z in l.split(',')]
        if len(k)>3 and k[0].isdigit() and ('rought' in l): ev[int(k[0])].append(','.join(k[1:6])[:80])
    for l in open('/private/tmp/claude-501/s/585736061122/scratchpad/games/'+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and c[0].isdigit():
            if c[5].startswith('Random Event Roll'): R[int(c[0])]=(int(c[1]),int(c[2]))
            if re.search('rought',c[5]): lab[int(c[0])].append((c[5],int(c[1]),int(c[2])))
    print(g)
    for t in sorted(R):
        if t in row and row[t][8]==0 and R[t][0]>1:
            x=R[t][1]-(NW[g][1] if g in NW else 0)
            p='-'
            for n,w in widths(int(row[t][13]),int(row[t][11]),seen,0):
                if x<w: p=n; break
                x-=w
            if 'rought' in p or ev[t] or lab[t]:
                tot[(p,bool(lab[t]),bool(ev[t]))]+=1; print('  t%d slice %s at %.0f  rolls %s  %s'%(t,p,x,lab[t],ev[t][:2]))
        for n,pl,m in P.get(t,[]): seen[n].add((pl,m))
print(tot)
