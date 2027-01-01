#!/usr/bin/env python3
"""leaks.py ROWS [goals]: what a seat holds unused at each reading, winners against the rest, and the table's correlation of each with winning."""
import json,sys,statistics as S,collections
goals=set((sys.argv[2] if len(sys.argv)>2 else 'science,civvis').split(','))
R=[]
for l in open(sys.argv[1]):
    r=json.loads(l)
    if r.get('kind')=='game' and r['player_target'] in goals:
        t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; r['T']={x['turn']:x for x in t}; R.append(r)
print(len(R),'seats',sum(r['win'] for r in R),'wins')
F={'treasury':lambda x:x['treasury'],'net gold':lambda x:x['net_gold'],'faith held':lambda x:x['faith'],'trade slots empty':lambda x:x['trade_capacity']-x['trade_routes'],'trade routes':lambda x:x['trade_routes'],'cities at housing cap':lambda x:x['near_housing'],'cities':lambda x:x['cities'],'citizens':lambda x:x['population'],'amenity balance':lambda x:x['amenity_balance'],'luxuries':lambda x:x['luxuries'],'districts':lambda x:x['districts'],'fighters':lambda x:x['fighters'],'military':lambda x:x['military'],'production':lambda x:x['production'],'science':lambda x:x['science'],'culture':lambda x:x['culture'],'food':lambda x:x['food']}
T=sorted({t for r in R for t in r['T']})[:12]; print('turns',T)
def num(v):
    if isinstance(v,(int,float)): return v
    if isinstance(v,(list,tuple)): return len(v)
    if isinstance(v,dict): return sum(v.values())
    return 0
for n,f in F.items():
    out=[]
    for t in T:
        def g(r):
            try: return num(f(r['T'][t]))
            except Exception: return None
        a=[v for r in R if r['win'] and t in r['T'] and (v:=g(r)) is not None]; b=[v for r in R if not r['win'] and t in r['T'] and (v:=g(r)) is not None]
        if a and b: out.append(f't{t} {S.mean(a):.1f}|{S.mean(b):.1f}')
    print(f'{n:22s}','  '.join(out))
