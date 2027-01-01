#!/usr/bin/env python3
"""what_wins.py T FILE...: among Science and free seats, which counts at turn T go with winning, table means and the seat's own Production, Science, Culture and cities at turn BASE taken out. A pattern, not a test."""
import json,sys,math,collections,re
T=int(sys.argv[1]); BASE=int(sys.argv[2]); files=sys.argv[3:]
d=lambda x:0 if not x else (x-10000)/10 if x>=9000 else x
R=[]
for f in files:
    for l in open(f):
        r=json.loads(l)
        if r.get('kind')=='game' and r['player_target'] in('science','civvis') and r.get('project_turns'): r['t']=(f,r['seed']); R.append(r)
P=lambda r:r['project_turns']
at=lambda r,f,t:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0)
keys=collections.Counter(k for r in R for k in P(r) if k.startswith(f'am{T}:'))
keys=[k for k,c in keys.items() if 0.04*len(R)<c]
gifts=[k for k in {k for r in R for k in P(r) if k.startswith('exp_') and P(r)[k]==1}]
base=[lambda r,f=f:at(r,f,BASE) for f in('production','science','culture','population')]+[lambda r:d(P(r).get(f'am{BASE}:cities'))]+[lambda r,g=g:float(P(r).get(g,0)==1) for g in gifts if sum(P(r).get(g,0)==1 for r in R)>100]
by=collections.defaultdict(list)
for i,r in enumerate(R): by[r['t']].append(i)
def center(v):
    out=[0]*len(v)
    for ix in by.values():
        m=sum(v[i] for i in ix)/len(ix)
        for i in ix: out[i]=v[i]-m
    return out
B=[]
def resid(v):
    v=center(v)
    for b,n in B:
        c=sum(x*y for x,y in zip(v,b))/n; v=[x-c*y for x,y in zip(v,b)]
    return v
for g in base:
    b=resid([g(r) for r in R]); n=sum(x*x for x in b)
    if n>1e-6: B.append((b,n))
w=resid([100*r['win'] for r in R]); out=[]
for k in keys:
    x=resid([d(P(r).get(k)) for r in R]); n=sum(a*a for a in x)
    if n<1e-6: continue
    b=sum(a*c for a,c in zip(x,w))/n; e=math.sqrt(sum((a*(c-b*a))**2 for a,c in zip(x,w)))/n; sd=math.sqrt(n/len(R)); m=sum(d(P(r).get(k)) for r in R)/len(R)
    out.append((b/e,b*sd,k,m,sd,b))
out.sort()
print(len(R),'seats',len(by),'tables; wins of 100 for one standard deviation more, given the seat at turn',BASE)
for z,s,k,m,sd,b in out[::-1][:28]+[(0,0,'...',0,0,0)]+out[:22]: print(f'{k:42s} mean {m:7.2f} sd {sd:6.2f}  {s:+5.1f} per sd (z {z:+.1f}), {b:+.1f} for one more')
