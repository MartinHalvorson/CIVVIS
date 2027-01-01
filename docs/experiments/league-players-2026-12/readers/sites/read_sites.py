#!/usr/bin/env python3
"""read_sites.py ROWS: points a district against the best site its city had, and what they earn later. Values are tenths + 10,000."""
import json,sys,os
sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
def bits(seed,pid):
    x=(seed*16+pid)&(2**64-1)
    x=((x^(x>>30))*0xbf58476d1ce4e5b9)&(2**64-1); x=((x^(x>>27))*0x94d049bb133111eb)&(2**64-1)
    return x^(x>>31)
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game']
R=[r for r in R if not bits(r['seed'],r['seat'])>>27&1]
F=('campus','industrial_zone','commercial_hub','harbor','theater_square','holy_site')
v=lambda r,k:(lambda x:0 if x is None else (x-10000)/10)(r['project_turns'].get(k))
for name,S in (('all seats without the coin',R),('Science and free',[r for r in R if r['player_target'] in('science','civvis')]),('winners',[r for r in R if r['win']])):
    print(name,len(S)); T=[0]*4
    for f in F:
        n,g,o,b=(sum(v(r,f'site:{f}:{w}') for r in S) for w in ('n','got','own','near')); T=[a+c for a,c in zip(T,(n,g,o,b))]
        if n:
            later=[(t,sum(v(r,f'am{t}:ad:{f}:now') for r in S)/max(1,sum(v(r,f'am{t}:ad:{f}:n') for r in S)),sum(v(r,f'am{t}:ad:{f}:n') for r in S)/len(S)) for t in (60,80,100,125)]
            print(f'  {f:16s} {n/len(S):5.2f} a seat: got {g/n:5.2f}, best on own ground {o/n:5.2f}, best near {b/n:5.2f} | standing, points each:',' '.join(f't{t} {k:.1f} x {p:.1f}' for t,p,k in later))
    if T[0]: print(f'  ALL {T[0]/len(S):.1f} a seat: got {T[1]/T[0]:.2f}, own {T[2]/T[0]:.2f} (room {(T[2]-T[1])/T[0]:.2f}), near {T[3]/T[0]:.2f} (room {(T[3]-T[1])/T[0]:.2f})')
    print('  friends, allies, levels:',[(t,*(round(sum(v(r,f'am{t}:{w}') for r in S)/max(1,len(S)),2) for w in ('friends','allies','levels'))) for t in (60,80,100,125)])
