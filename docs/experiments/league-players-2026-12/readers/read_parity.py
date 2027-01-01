#!/usr/bin/env python3
"""read_parity.py ROWS [target]: even against odd seats of one goal, all tables pooled, errors by table."""
import json,math,sys,collections
T=set((sys.argv[2] if len(sys.argv)>2 else 'science').split(','))
G=collections.defaultdict(list); vic=collections.defaultdict(collections.Counter)
for l in open(sys.argv[1]):
    r=json.loads(l)
    if r.get('kind')=='game':
        t=r['trace']; t=json.loads(t) if isinstance(t,str) else t
        G[r['seed']].append((1-r['seat']%2,r['player_target'],float(r['win']),dict({x['turn']:x for x in t},boosts=r.get('techs_boosted',0)+r.get('civics_inspired',0))))
        if r['win'] and r['player_target'] in T: vic[1-r['seat']%2][r['victory']]+=1
print(len(G),'games')
def read(f,name,scale=1):
    A=[[],[]]; per=[]
    for g in G.values():
        q=[(e,f(w,t)) for e,goal,w,t in g if goal in T]; q=[(e,v) for e,v in q if v is not None]
        for e,v in q: A[e].append(v)
        per.append(q)
    if not (A[0] and A[1]): return
    m=[sum(a)/len(a) for a in A]
    se=math.sqrt(sum(sum((1 if e else -1)*(v-m[e])/len(A[e]) for e,v in q)**2 for q in per))
    d=m[1]-m[0]; print(f'{name}: even {scale*m[1]:.1f} (n {len(A[1])}) v odd {scale*m[0]:.1f} (n {len(A[0])}): {scale*d:+.1f} (error {scale*se:.1f}, z {d/se:+.1f})')
read(lambda w,t:w,'wins of 100',100)
read(lambda w,t:t['boosts'],'boosts a seat')
for t in (60,80,100,125,150):
    for f in ('production','science','culture'): read(lambda w,x,t=t,f=f:(x.get(t) or {}).get(f),f't{t} {f}')
print('victories even',dict(vic[1]),'odd',dict(vic[0]))
