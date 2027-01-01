#!/usr/bin/env python3
"""read.py: Science and free seats with the rule on every such seat against main, paired by map."""
import json,statistics as st,collections,os
D=os.path.dirname(os.path.abspath(__file__))
def rows(n):
    T=collections.defaultdict(list)
    for r in map(json.loads,open(f'{D}/{n}.jsonl')):
        if r.get('kind')=='game': T[r['seed']].append(r)
    return T
A,B=rows('base'),rows('commit'); both=sorted(set(A)&set(B)); print(len(A),len(B),'maps, in both',len(both))
ours=lambda T,s:[r for r in T[s] if r['player_target'] in ('science','civvis')]
at=lambda t,k:lambda r:float(next((x.get(k) or 0 for x in r['trace'] if x['turn']==t),0))
def pair(name,f,over=sum):
    d=[over([f(r) for r in ours(B,s)])-over([f(r) for r in ours(A,s)]) for s in both]
    e=st.stdev(d)/len(d)**.5; a=st.mean(over([f(r) for r in ours(A,s)]) for s in both)
    print(f'{name:34s} main {a:8.3f}  change {st.mean(d):+8.3f}  error {e:.3f}  z {st.mean(d)/e if e else 0:+.1f}')
print('sums over the Science and free seats of a table, then means over them')
both=[s for s in both if ours(A,s) and ours(B,s)]
pair('games won by one of them',lambda r:float(r['win']))
for t in (60,80,100): pair(f'Wonders at t{t}',at(t,'wonders'))
for t in (80,100): pair(f'Amenity balance at t{t}',at(t,'amenity_balance'),st.mean)
for k in ('production','science','culture'): pair(f'{k} at t100',at(100,k),st.mean)
pair('turn the game ends',lambda r:float(r['turn']),st.mean)
