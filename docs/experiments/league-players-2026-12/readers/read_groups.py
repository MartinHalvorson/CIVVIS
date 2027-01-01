#!/usr/bin/env python3
"""read_groups.py ROWS [goals]: four gifts dealt by four independent bits; wins per 100 for each, regressed inside each table, errors by table."""
import json,math,sys,collections
import os
NAMES=os.environ.get('NAMES','ORDER,UNITS,BUILT,REST').split(',')
def bits(seed,pid):
    x=(seed*16+pid)&(2**64-1)
    x=((x^(x>>30))*0xbf58476d1ce4e5b9)&(2**64-1)
    x=((x^(x>>27))*0x94d049bb133111eb)&(2**64-1)
    return ((x^(x>>31))>>int(os.environ.get('FIRST','0')))&(2**len(NAMES)-1)
def inv(A):
    n=len(A); M=[r[:]+[float(i==j) for j in range(n)] for i,r in enumerate(A)]
    for i in range(n):
        p=max(range(i,n),key=lambda r:abs(M[r][i])); M[i],M[p]=M[p],M[i]; d=M[i][i]; M[i]=[v/d for v in M[i]]
        for r in range(n):
            if r!=i: f=M[r][i]; M[r]=[u-f*v for u,v in zip(M[r],M[i])]
    return [r[n:] for r in M]
def fit(rows,y):
    """within-table least squares, errors clustered by table"""
    G=collections.defaultdict(list)
    for r in rows: G[r['seed']].append(r)
    P=range(len(NAMES)); D=[]
    for g in G.values():
        x=[[(bits(r['seed'],r['seat'])>>b)&1 for b in P] for r in g]; v=[float(y(r)) for r in g]; n=len(g)
        mx=[sum(c)/n for c in zip(*x)]; my=sum(v)/n; D.append([([a-m for a,m in zip(q,mx)],w-my) for q,w in zip(x,v)])
    A=[[sum(x[i]*x[j] for t in D for x,_ in t) for j in P] for i in P]; I=inv(A)
    c=[sum(x[i]*v for t in D for x,v in t) for i in P]; b=[sum(I[i][j]*c[j] for j in P) for i in P]
    S=[[0.0]*len(NAMES) for _ in P]
    for t in D:
        u=[sum(x[i]*(v-sum(b[k]*x[k] for k in P)) for x,v in t) for i in P]
        for i in P:
            for j in P: S[i][j]+=u[i]*u[j]
    f=len(D)/(len(D)-1)
    return b,[math.sqrt(f*sum(I[i][k]*S[k][l]*I[l][i] for k in P for l in P)) for i in P],len(D)
if __name__=='__main__':
    R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game']
    for r in R:
        t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; r['T']={x['turn']:x for x in t}
    out=[('wins per 100',lambda r:100*r['win']),('boosted techs',lambda r:r['techs_boosted']),('inspired civics',lambda r:r['civics_inspired'])]
    for t in (60,100):
        for f in ('science','culture','production'): out.append((f'{f} t{t}',lambda r,t=t,f=f:r['T'].get(t,{}).get(f,0)))
    for name,y in out:
        b,e,n=fit(R,y); print(f'{name:16s}','  '.join(f'{N} {x:+.2f} (error {s:.2f}, z {x/s:+.1f})' for N,x,s in zip(NAMES,b,e)),f' {n} tables')
    if len(sys.argv)>2:
        for goal in sorted({r['player_target'] for r in R}):
            S=[r for r in R if r['player_target']==goal]; print(f'  {goal:11s} n {len(S)}',end=' ')
            for b in range(len(NAMES)):
                a=[100*r['win'] for r in S if bits(r['seed'],r['seat'])>>b&1]; c=[100*r['win'] for r in S if not bits(r['seed'],r['seat'])>>b&1]
                print(f'{NAMES[b]} {sum(c)/max(1,len(c)):.1f}->{sum(a)/max(1,len(a)):.1f}',end='  ')
            print()
