"""read_won_war.py ROWS: three cities taken free on turn 80 (SOON) or 105 (LATE), one seat a table each, against the
table's other Science and free seats. Fits inside each table, errors by table. Written before the rows were back."""
import json,sys
import read_groups as G
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game' and r['player_target'] in('science','civvis')]
pt=lambda r:r.get('project_turns') or {}
# Every row holds every counter, zeros too: the value tells, not the key.
val=lambda r,k:pt(r).get(k) or 0
F=[lambda r:val(r,'exp_conquest_soon')>0,lambda r:val(r,'exp_conquest_late')>0]; G.NAMES=['SOON','LATE']
code={(r['seed'],r['seat']):sum(1<<j for j,f in enumerate(F) if f(r)) for r in R}; G.bits=lambda s,p:code[s,p]
T=len({r['seed'] for r in R}); print(len(R),'seats',T,'tables; dealt',[sum(map(f,R)) for f in F],'both',sum(F[0](r) and F[1](r) for r in R))
assert all(sum(map(f,R))<=T for f in F),'more than one seat a table dealt'
tr=lambda k,t:(lambda r:next((x.get(k) or 0 for x in r['trace'] if x['turn']==t),0))
Y=[('wins per 100',lambda r:100*r['win']),('given cities',lambda r:val(r,'exp_conquest_taken')),('cities taken, all',lambda r:r['cities_taken']),('cities lost',lambda r:r['cities_lost'])]+[(f'{k} t{t}',tr(k,t)) for k in('cities','science','production','culture','population','amenity_balance') for t in(80,90,100,125)]
for n,y in Y:
    b,e,_=G.fit(R,y); c=[r for r in R if not code[r['seed'],r['seat']]]
    print(f'{n:20s} others {sum(map(y,c))/len(c):7.1f}  '+'  '.join(f'{m} {v:+.2f} (error {s:.2f}, z {v/s if s else 0:+.1f})' for m,v,s in zip(G.NAMES,b,e)))
fit={n:G.fit(R,y)[:2] for n,y in Y}
for i,(m,f,t) in enumerate(zip(G.NAMES,F,(100,125))):
    S=[r for r in R if f(r)]; got=[val(r,'exp_conquest_taken') for r in S]; full=100*sum(g>=3 for g in got)/max(1,len(S))
    print(f'{m}: {len(S)} dealt; cities given 0/1/2/3:',[got.count(k) for k in range(4)],f'| three given in {full:.0f}% (mark 80%)',f'| cities t{t} {fit[f"cities t{t}"][0][i]:+.2f} (mark +2.0)',f'| raw wins {100*sum(r["win"] for r in S)/max(1,len(S)):.1f}')
    w,e=fit['wins per 100'][0][i],fit['wins per 100'][1][i]
    print(f'   delivery {"PASSED" if full>=80 and fit[f"cities t{t}"][0][i]>=2 else "MISSED"}; wins {w:+.1f}, z {w/e if e else 0:+.1f} (mark +10 at z 3): {"PASSED" if w>=10 and e and w/e>=3 else "MISSED"}')
