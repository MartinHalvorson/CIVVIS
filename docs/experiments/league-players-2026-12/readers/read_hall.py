#!/usr/bin/env python3
"""read_hall.py ROWS: the four cells of HALL (bit 9) and SPREAD (bit 10), each against neither, within the table, errors by table;
then who built what, and Amenities a city by source."""
import json,math,sys,collections
def bits(seed,pid):
    x=(seed*16+pid)&(2**64-1)
    x=((x^(x>>30))*0xbf58476d1ce4e5b9)&(2**64-1); x=((x^(x>>27))*0x94d049bb133111eb)&(2**64-1)
    return ((x^(x>>31))>>9)&3
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game']
T=collections.defaultdict(list)
for r in R: r['b']=bits(r['seed'],r['seat']); T[r['seed']].append(r)
name={0:'neither',1:'hall',2:'spread',3:'both'}
def solve(A,b):
    n=len(A); M=[a[:]+[v] for a,v in zip(A,b)]
    for i in range(n):
        p=max(range(i,n),key=lambda r:abs(M[r][i])); M[i],M[p]=M[p],M[i]; d=M[i][i]; M[i]=[v/d for v in M[i]]
        for r in range(n):
            if r!=i: f=M[r][i]; M[r]=[u-f*v for u,v in zip(M[r],M[i])]
    return [m[n] for m in M]
def cells(y,rows=None):
    D=[]
    for g in T.values():
        g=[r for r in g if rows is None or rows(r)]
        if len(g)<2: continue
        x=[[float(r['b']==k) for k in (1,2,3)] for r in g]; v=[float(y(r)) for r in g]; n=len(g)
        mx=[sum(c)/n for c in zip(*x)]; my=sum(v)/n; D.append([([a-m for a,m in zip(q,mx)],w-my) for q,w in zip(x,v)])
    A=[[sum(x[i]*x[j] for t in D for x,_ in t) for j in range(3)] for i in range(3)]
    b=solve(A,[sum(x[i]*v for t in D for x,v in t) for i in range(3)])
    I=[solve(A,[float(i==j) for i in range(3)]) for j in range(3)]
    S=[[0.0]*3 for _ in range(3)]
    for t in D:
        u=[sum(x[i]*(v-sum(p*q for p,q in zip(b,x))) for x,v in t) for i in range(3)]
        for i in range(3):
            for j in range(3): S[i][j]+=u[i]*u[j]
    e=[math.sqrt(sum(I[i][k]*S[k][l]*I[i][l] for k in range(3) for l in range(3))) for i in range(3)]
    return '  '.join(f'{name[k+1]} {b[k]:+.2f} (error {e[k]:.2f}, z {b[k]/e[k]:+.1f})' for k in range(3))
print(len(T),'tables; seats',{name[k]:sum(r['b']==k for r in R) for k in range(4)},'wins of 100',{name[k]:round(100*sum(r['win'] for r in R if r['b']==k)/max(1,sum(r['b']==k for r in R)),1) for k in range(4)})
print('wins of 100     ',cells(lambda r:100*r['win']))
print('  science+free  ',cells(lambda r:100*r['win'],lambda r:r['player_target'] in('science','civvis')))
def tr(r,t,f):
    for x in r['trace']:
        if x['turn']==t: return x.get(f) or 0
    return 0
for t in (60,100):
    for f in ('cities','population','production','science','culture'): print(f't{t} {f:11s}',cells(lambda r:tr(r,t,f)))
def am(r,t,k):
    v=r['project_turns'].get(f'am{t}:{k}'); return 0 if v is None else (v-10000)/10
print('cities lost     ',cells(lambda r:r['cities_lost']),'\nrevolts         ',cells(lambda r:r['loyalty_revolts']))
for t in (40,60,80,100,120):
    for k in range(4):
        G=[r for r in R if r['b']==k and am(r,t,'cities')]
        n=len(G); c=sum(am(r,t,'cities') for r in G)
        print(f't{t} {name[k]:8s}',f"chamber {sum(am(r,t,'chamber')>0 for r in G)/n:.0%} ancestral {sum(am(r,t,'ancestral')>0 for r in G)/n:.0%}",' '.join(f"{q} {sum(am(r,t,q) for r in G)/c:.0%}" for q in ('governed','garrisoned','complex','arena','district','at3','at5','tight')))
