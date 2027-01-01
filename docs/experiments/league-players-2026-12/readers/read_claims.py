#!/usr/bin/env python3
"""read_claims.py ROWS...: one seat a table has each claim; effect against the table's other Science and free seats, errors by table."""
import json,sys,collections,math
import read_groups as G
C=['exp_colosseum','exp_oracle','exp_librule','exp_oxford','exp_two_techs']; W=['colosseum','oracle','great_library']; G.NAMES=['COLOSSEUM','ORACLE','LIBRARY','OXFORD','TWO TECHS']
R=[r for f in sys.argv[1:] for r in map(json.loads,open(f)) if r.get('kind')=='game' and r['player_target'] in('science','civvis')]
code={(r['seed'],r['seat']):sum(1<<i for i,c in enumerate(C) if r['project_turns'].get(c)) for r in R}
keep=[i for i in range(len(C)) if sum(c>>i&1 for c in code.values())>1]
G.NAMES=[G.NAMES[i] for i in keep]; code={k:sum(1<<j for j,i in enumerate(keep) if c>>i&1) for k,c in code.items()}
G.bits=lambda seed,pid: code[seed,pid]
am=lambda r,k:(lambda v:0 if v is None else (v-10000)/10)(r['project_turns'].get(k))
tr=lambda f,t:(lambda r:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0))
Y=[('wins per 100',lambda r:100*r['win'])]
for t in (60,80,100): Y+=[(f'{w} held t{t}',lambda r,w=w,t=t:100*(f'am{t}:built:{w}' in r['project_turns'])) for w in W]
Y+=[(f'city-steps t{t}',lambda r,t=t:am(r,f'am{t}:at3')+am(r,f'am{t}:at5')) for t in (80,100)]
Y+=[(f'{f} t{t}',tr(f,t)) for f,t in (('cities',60),('production',60),('production',80),('production',100),('science',80),('science',100),('culture',80))]
P=lambda r,k:r['project_turns'].get(k)
if any(P(r,'ox:civic') for r in R):
    Y+=[('techs t125',tr('techs',125)),('Oxford held at the end',lambda r:100*bool(P(r,'ox:held'))),('Mars, by t140',lambda r:100*(0<(P(r,'launch_mars_colony') or 0)<=140)),('last ship, by t145',lambda r:100*(0<(P(r,'exoplanet_expedition') or 0)<=145))]
    q=lambda v:(lambda v:[v[len(v)*i//10] for i in (1,3,5,7,9)])(sorted(v)) if v else None
    for n,H in (('OXFORD seats',[r for r in R if P(r,'exp_oxford')]),('other Science and free seats',[r for r in R if not P(r,'exp_oxford')])):
        print(n,len(H),'civic',q([P(r,'ox:civic') for r in H if P(r,'ox:civic')]),'begun',q([P(r,'ox:begun') for r in H if P(r,'ox:begun')]),'held',q([P(r,'ox:held') for r in H if P(r,'ox:held')]),'by %.0f%%'%(100*sum(1 for r in H if P(r,'ox:held'))/max(1,len(H))))
print(len(R),'seats; with each claim',[sum(c>>i&1 for c in code.values()) for i in range(len(keep))])
for n,y in Y:
    b,e,k=G.fit(R,y); base=[y(r) for r in R if not code[r['seed'],r['seat']]]
    print(f'{n:26s} controls {sum(base)/max(1,len(base)):7.2f}  '+'  '.join(f'{m} {v:+.2f} (error {s:.2f}, z {v/s if s else 0:+.1f})' for m,v,s in zip(G.NAMES,b,e)))
