# gprule.py: does each new Great Person come from the lowest era with somebody left that the world has not passed, at random?
import sys,os,collections; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from gpdraw import load,BY,E,G
def eras(g):
    # the turn each world era began: quests are handed out again on it, so the era-change turns are the peaks of "Selecting a random new quest"
    T=collections.Counter(int(l.split(', ')[0]) for l in open(G+g+'/RandCalls.csv',errors='ignore') if 'Selecting a random new quest' in l)
    return T
ok=collections.Counter(); seen=set(); miss=[]; H=collections.Counter()
for g in sorted(os.listdir(G)):
    if not (os.path.exists(G+g+'/Game_GreatPeople.csv') and os.path.exists(G+g+'/RandCalls.csv')): continue
    A,D=load(g); add=[a for a in A if a[1].startswith('Added')]
    if not add or add[0][0]!='1': continue
    CG=[a for a in A if a[1].startswith('Added') and 'COMANDANTE' in a[3]]; print(g,'adds',len(add),'draws',len(D),'comandante adds',len(CG)); D=[d for d in D]; J=0
    std=g.startswith('std'); used=collections.Counter()
    for a in add:
        t,name,cl,e=int(a[0]),a[2],a[3][19:],E.index(a[4]); left=BY[cl,e]-used[cl,e]
        while J<len(D) and (D[J][0]<t or (D[J][0]==t and D[J][1]!=left)): J+=1; H['skipped draw']+=1
        d=D[J] if J<len(D) else (t,-1,-1); J+=1
        if (g[:4],t,name) in seen: used[cl,e]+=1; continue
        we=0 if std and t<61 else 1 if std and t<108 else 2 if std else 0 if t<31 else min(8,1+(t-31)//20)
        want=[x for x in range(we,9) if BY[cl,x]-used[cl,x]>0]
        low=[x for x in range(0,9) if BY[cl,x]-used[cl,x]>0]
        r1=bool(want) and want[0]==e; r2=bool(low) and low[0]==e; size=BY[cl,e]-used[cl,e]==d[1]
        ok['era rule',r1]+=1; ok['lowest era of all',r2]+=1; ok['range',size]+=1
        if not r1 or not size: miss.append((g,t,cl,'era',e,'world',we,'want',want[:2],'left',BY[cl,e]-used[cl,e],'draw',d))
        if d[1]>1: H[d[1],d[2]]+=1
        used[cl,e]+=1
print(dict(ok)); print(*miss[:40],sep='\n'); print({n:[H[n,i] for i in range(n)] for n in (2,3,4,5,6)})
