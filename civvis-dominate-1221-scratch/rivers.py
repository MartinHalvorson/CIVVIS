# does the count of floodable rivers follow discovery? count by turn, floods by river name, range of the volcano pick
import re,collections
from wheellib import G
for g in ('races1','races2','std1','split6b'):
    rows={}; first={}; n=collections.Counter()
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        if re.match(r'\d+, \d+, -?\d+, ',l):
            c=[float(x) for x in l.split(',') if x.strip()]; rows[int(c[0])]=(int(c[13]),int(c[11]),int(c[9]))
        k=[z.strip() for z in l.split(',')]
        if len(k)>4 and k[1] in('FLOOD','FLOOD MITIGATED'): n[k[3]]+=1; first.setdefault(k[3],int(k[0]))
    ch=[]; p=None
    for t in sorted(rows):
        if rows[t][0]!=p: ch.append('t%d:%d'%(t,rows[t][0])); p=rows[t][0]
    pick=[]
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and c[5]=='Choose Active Volcano Roll': t=int(c[0]); pick.append('t%d: %s asleep in reach, %d active of %d'%(t,c[1],rows.get(t,(0,0,0))[1],rows.get(t,(0,0,0))[2]))
    print(g,' '.join(ch)); print('   ',len(n),'rivers flooded',dict(n.most_common(20))); print('   ',pick)
