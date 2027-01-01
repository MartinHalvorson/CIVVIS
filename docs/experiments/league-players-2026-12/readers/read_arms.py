#!/usr/bin/env python3
"""Compare base, free2 and paid, map by map: read_arms.py [FOLDER]. Refuses unless every arm is complete."""
import json,math,pathlib,sys
R=pathlib.Path(sys.argv[1] if len(sys.argv)>1 else pathlib.Path(__file__).parent)
WANT={'fresh':300,'science':200}; ARMS=('base','free2','paid')   # `free` is void: see PREREG.md
def load(p):
    out={}
    for l in open(p):
        r=json.loads(l) if l.strip() else {}
        if r.get('kind')=='game':
            t=r.get('trace') or []; r['t']={x['turn']:x for x in (json.loads(t) if isinstance(t,str) else t)}; out[r['seed']]=r
    return out
D={}
for a in ARMS:
    for k,n in WANT.items():
        p=R/a/f'{k}.jsonl'
        got=load(p) if p.exists() else {}
        if len(got)!=n: sys.exit(f'{a}/{k}: {len(got)} of {n} games. No reading before all arms are complete.')
        D[a,k]=got
for k in WANT:
    s={frozenset(D[a,k]) for a in ARMS}
    if len(s)!=1: sys.exit(f'{k}: the arms did not play the same maps')
def pair(v):
    n=len(v); m=sum(v)/n; se=math.sqrt(sum((x-m)**2 for x in v)/(n-1)/n) if n>1 else 0
    return m,se,(m/se if se else 0)
def wins(a,ks):
    v=[D[a,k][s]['win']-D['base',k][s]['win'] for k in ks for s in D['base',k]]
    b=sum(D['base',k][s]['win'] for k in ks for s in D['base',k]); m,se,z=pair(v)
    return m,z,f'{a:5}{"+".join(ks):15} wins {b} to {b+sum(v)} of {len(v)}  {100*m:+.1f} of 100 (error {100*se:.1f}, z {z:+.2f})'
free=[wins('free2',[k]) for k in WANT]; paid=wins('paid',list(WANT))
for w in (*free,*(wins('paid',[k]) for k in WANT),paid): print(w[2])
def moved(a,k,t,f):
    q=[D[a,k][s]['t'][t][f]-D['base',k][s]['t'][t][f] for s in D['base',k] if t in D[a,k][s]['t'] and t in D['base',k][s]['t']]
    return sum(q)/len(q) if q else 0
void=[k for k in WANT if moved('free2',k,60,'trade_capacity')<2 or moved('free2',k,60,'trade_routes')<1.5]
if void: sys.exit(f'FREE: VOID on {void}: the free routes never reached the game, so its wins say nothing')
print('FREE:','worth pursuing' if any(m>=.15 and z>=3 for m,z,_ in free) else 'below +15 of 100 on both tables: close the idea')
print('PAID:','candidate, needs fresh maps' if paid[1]>=2.5 else 'not a candidate')
for a in ('free2','paid'):
    for k in WANT:
        for t in (60,100):
            row=[]
            for f in ('cities','population','production','science','culture','trade_capacity','trade_routes'):
                q=[(D[a,k][s]['t'][t][f],D['base',k][s]['t'][t][f]) for s in D['base',k] if all(t in D[x,k][s]['t'] and D[x,k][s]['t'][t].get(f) is not None for x in (a,'base'))]
                if q: m,se,z=pair([x-y for x,y in q]); row.append(f'{f} {sum(y for _,y in q)/len(q):.1f}{m:+.1f} (z {z:+.1f})')
            print(f'  {a} {k} t{t}:','; '.join(row) or 'no trace')
