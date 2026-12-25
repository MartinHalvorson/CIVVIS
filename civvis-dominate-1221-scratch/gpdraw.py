# gpdraw.py: every "Added to Present Timeline" beside the logged draw: whose turn, class, era, how many of that era were left
import os,collections,sqlite3,json,sys
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
c=sqlite3.connect('/private/tmp/claude-501/s/719078241382/scratchpad/dg.sqlite')
P={r[0]:(r[1][19:],r[2]) for r in c.execute('select GreatPersonIndividualType,GreatPersonClassType,EraType from GreatPersonIndividuals')}
E=['ERA_ANCIENT','ERA_CLASSICAL','ERA_MEDIEVAL','ERA_RENAISSANCE','ERA_INDUSTRIAL','ERA_MODERN','ERA_ATOMIC','ERA_INFORMATION','ERA_FUTURE']
BY=collections.Counter((k,E.index(e)) for k,e in P.values())
def load(g):
    A=[[x.strip() for x in l.split(',')] for l in open(G+g+'/Game_GreatPeople.csv',errors='ignore')][1:]
    D=[l.rstrip('\n').split(', ') for l in open(G+g+'/RandCalls.csv',errors='ignore') if 'random new Great Person' in l]
    return A,[(int(d[0]),int(d[1]),int(d[2])) for d in D]
if __name__=='__main__':
    for cl in sorted({k for k,_ in BY}): print(cl,[BY[cl,e] for e in range(9)])
    for g in sys.argv[1:]:
        A,D=load(g); add=[a for a in A if a[1].startswith('Added')]
        print(g,'adds',len(add),'draws',len(D))
        used=collections.Counter(); seq=collections.defaultdict(list); i=0
        for a in add:
            t,name,cl,e=int(a[0]),a[2],a[3][19:],E.index(a[4]); left=BY[cl,e]-used[cl,e]; used[cl,e]+=1
            d=D[i] if i<len(D) else None; i+=1
            seq[cl].append((t,e,left,d))
        for cl in seq: print('  ',cl,' '.join('t%d:e%d left%d %s'%(t,e,l,'' if d is None else 'roll t%d %d/%d'%(d[0],d[2],d[1])) for t,e,l,d in seq[cl]))
