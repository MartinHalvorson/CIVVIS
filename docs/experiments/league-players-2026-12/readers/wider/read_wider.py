#!/usr/bin/env python3
"""read_wider.py COIN GOALS FILE...: a coin's effect on wins per 100 and on the economy, each file regressed inside its tables, then pooled by precision. GOALS: all, race (science, civvis) or rest. Refuses win rates below 250 tables a file."""
import json,math,sys,collections
coin,goals,files=sys.argv[1],sys.argv[2],sys.argv[3:]
race=('science','civvis')
def fit(rows,y):
    # one treated flag, table means taken out of both sides, errors clustered by table
    by=collections.defaultdict(list)
    for r in rows: by[r['seed']].append((1.0 if (r.get('project_turns') or {}).get(coin) else 0.0,y(r)))
    sxx=0; sxy=0; keep=[]
    for v in by.values():
        n=len(v); mx=sum(a for a,_ in v)/n; my=sum(b for _,b in v)/n
        d=[(a-mx,b-my) for a,b in v]; keep.append(d); sxx+=sum(a*a for a,_ in d); sxy+=sum(a*b for a,b in d)
    b=sxy/sxx; meat=sum(sum(a*(c-b*a) for a,c in d)**2 for d in keep); return b,math.sqrt(meat)/sxx
def at(f,t): return lambda r:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0)
Y=[('wins per 100',lambda r:100*r['win'])]+[(f'{f} t{t}',at(f,t)) for f,t in (('production',80),('production',100),('production',125),('science',80),('science',100),('science',125))]
pool=collections.defaultdict(list)
for path in files:
    R=[r for r in map(json.loads,open(path)) if r.get('kind')=='game' and (goals=='all' or (r['player_target'] in race)==(goals=='race'))]
    tables=len({r['seed'] for r in R}); on=sum(bool((r.get('project_turns') or {}).get(coin)) for r in R)
    print(f"{path.split('/')[-1]}: {tables} tables, {len(R)} seats, {on} with {coin}")
    for name,y in Y:
        if name.startswith('wins') and tables<250: print('  no win rate below 250 tables'); continue
        b,e=fit(R,y); m=sum(map(y,R))/len(R); pool[name].append((b,e)); print(f'  {name:16s} mean {m:7.1f}  {b:+7.2f} (error {e:.2f}, z {b/e:+.1f})')
    if tables>=250:
        for g in sorted({r['player_target'] for r in R}):
            S=[r for r in R if r['player_target']==g]; w=lambda H:100*sum(r['win'] for r in H)/max(1,len(H)); h=lambda r:bool((r.get('project_turns') or {}).get(coin))
            print(f'    {g:11s} {len(S):5d} seats  wins {w([r for r in S if not h(r)]):.1f} -> {w([r for r in S if h(r)]):.1f}')
if len(files)>1 and len(pool['wins per 100'])==len(files):
    v=pool['wins per 100']; W=sum(1/e**2 for _,e in v); b=sum(x/e**2 for x,e in v)/W; print(f'TOGETHER wins per 100 {b:+.2f} (error {W**-.5:.2f}, z {b*W**.5:+.1f})')
