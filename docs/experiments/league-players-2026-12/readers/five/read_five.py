#!/usr/bin/env python3
"""read_five.py ROWS...: each Science and free seat holds each rule by its own coin; wins per 100 for each, regressed inside each table, errors by table. Says no win rate below 400 tables."""
import json,os,sys
import read_groups as G
C=['exp_hub','exp_last_chops','exp_allied','exp_setups','exp_republic']; N=['HUB','CHOPS','ALLIED','SETUPS','REPUBLIC']
if os.getenv('COINS'): C=os.environ['COINS'].split(','); N=[c.replace('exp_','').replace('free_','').upper() for c in C]
R=[r for f in sys.argv[1:] for r in map(json.loads,open(f)) if r.get('kind')=='game' and r['player_target'] in('science','civvis')]
has=lambda r,c:bool(r['project_turns'].get(c))
keep=[i for i,c in enumerate(C) if any(has(r,c) for r in R)]
def use(cols,names):
    G.NAMES=names; code={(r['seed'],r['seat']):sum(1<<j for j,f in enumerate(cols) if f(r)) for r in R}; G.bits=lambda s,p:code[s,p]
main=[(lambda r,c=C[i]:has(r,c)) for i in keep]; names=[N[i] for i in keep]
tables=len({r['seed'] for r in R}); print(len(R),'seats,',tables,'tables; with each rule',[sum(f(r) for r in R) for f in main])
tr=lambda f,t:(lambda r:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0))
Y=[(f'{f} t{t}',tr(f,t)) for t in (60,80,100,125) for f in ('production','science','culture','population','amenity_balance')]
if tables>=400: Y=[('wins per 100',lambda r:100*r['win'])]+Y
def show(Y):
    for n,y in Y:
        b,e,_=G.fit(R,y); print(f'{n:22s} mean {sum(map(y,R))/len(R):7.1f}  '+'  '.join(f'{m} {v:+.2f} (error {s:.2f}, z {v/s if s else 0:+.1f})' for m,v,s in zip(G.NAMES,b,e)))
use(main,names); show(Y)
if tables>=400:
    for goal in ('science','civvis'):
        S=[r for r in R if r['player_target']==goal]; w=lambda H:100*sum(r['win'] for r in H)/max(1,len(H))
        print(goal,len(S),'  '.join(f'{m} {w([r for r in S if not f(r)]):.1f}->{w([r for r in S if f(r)]):.1f}' for m,f in zip(names,main)))
    if 'HUB' in names and 'ALLIED' in names:
        use(main+[lambda r:has(r,'exp_hub') and has(r,'exp_allied')],names+['HUB AND ALLIED TOGETHER']); show(Y[:1])
