# where natural-wonder volcanoes sit: the roll on turns when one erupted, and the wheel up to the ends of floods / eruptions
from wheellib import *
for g in ('split6b','all1','war1'):
    row={};P=place(g);seen=collections.defaultdict(set);R={};nw=collections.defaultdict(list)
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        if re.match(r'\d+, \d+, -?\d+, ',l): c=[float(x) for x in l.split(',') if x.strip()]; row[int(c[0])]=c
        k=[z.strip() for z in l.split(',')]
        if len(k)>4 and k[1]!='ENHANCED TILES' and k[0].isdigit(): nw[int(k[0])].append(k[1]+' '+k[2][-1:]+' '+k[3][:22])
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and c[5].startswith('Random Event Roll'): R[int(c[0])]=(int(c[1]),int(c[2]))
    print(g)
    for t in sorted(R):
        if t in row and any('LOC_FEATURE' in x or 'FLOOD' in x or 'ERUPTION' in x or 'Blizzard' in x or 'Dust' in x for x in nw[t]):
            w=widths(int(row[t][13]),int(row[t][11]),seen,0)
            f=sum(x for n,x in w if n.startswith('FLOOD')); e=sum(x for n,x in w if n.startswith('ERUPTION'))
            print('  t%d roll %s of %d  floods end %.0f, +eruptions %.0f   nw=%d  %s'%(t,R[t][1],R[t][0],f,f+e,row[t][10],nw[t][:2]))
        for n,pl,m in P.get(t,[]):
            seen[n].add((pl,m))
