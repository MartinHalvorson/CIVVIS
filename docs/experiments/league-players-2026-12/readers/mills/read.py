#!/usr/bin/env python3
"""read.py ROWS...: seats with the coin exp_mills against the others of their own table; no win rate below 400 tables."""
import json,sys,os
sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import read_groups as G
R=[r for f in sys.argv[1:] for r in map(json.loads,open(f)) if r.get('kind')=='game' and r['player_target'] in('science','civvis')]
has=lambda r:bool(r['project_turns'].get('exp_mills'))
code={(r['seed'],r['seat']):int(has(r)) for r in R}; G.NAMES=['MILLS']; G.bits=lambda s,p:code[s,p]
tables=len({r['seed'] for r in R}); print(len(R),'seats,',tables,'tables, dealt',sum(map(has,R)))
am=lambda k,t:(lambda r:(r['project_turns'].get(f'am{t}:{k}',10000)-10000)/10)
tr=lambda f,t:(lambda r:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0))
Y=[(f'{k} t{t}',am(k,t)) for k in('mill:held','mill:farms','mill:banks','mill:exchanges') for t in(40,60,80,100)]
Y+=[(f'{f} t{t}',tr(f,t)) for f in('production','food','science','culture','net_gold','population') for t in(40,60,80,100)]
if tables>=400: Y=[('wins per 100',lambda r:100*r['win'])]+Y
mean=lambda H,y:sum(map(y,H))/max(1,len(H))
for n,y in Y:
    b,e,_=G.fit(R,y); print(f'{n:20s} others {mean([r for r in R if not has(r)],y):8.2f} dealt {mean([r for r in R if has(r)],y):8.2f}  effect {b[0]:+.2f} (error {e[0]:.2f}, z {b[0]/e[0] if e[0] else 0:+.1f})')
