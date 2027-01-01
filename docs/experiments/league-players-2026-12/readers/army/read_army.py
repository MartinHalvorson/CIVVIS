"""read_army.py ARMY.jsonl BASE.jsonl: what a given army does; war and wall technologies. Says no win rate."""
import json,sys
q=lambda v,p:sorted(v)[min(len(v)-1,int(p*len(v)))] if v else None
def first(r):
    t=[x if isinstance(x,int) else (x[0] if isinstance(x,list) else x.get('turn')) for x in (r.get('war_starts') or [])]; return min(t) if t else None
def posture(r,t):
    c=[a['posture'] for a in r['victory_portfolio']['trace'] if a['turn']<=t]; return c[-1] if c else None
for f in sys.argv[1:]:
    A=[r for r in map(json.loads,open(f)) if r.get('kind')=='game']; S=[r for r in A if r['player_target']=='domination']; n=len(S); pt=lambda r:r.get('project_turns') or {}
    tr=lambda r,t,k:next((x[k] for x in r['trace'] if x['turn']==t),0) or 0
    m=lambda g:round(sum(g(r) for r in S)/n,2)
    print(f'\n{f}: {n} Domination seats; dealt {sum((pt(r).get("exp_army") or 0)>0 for r in S)}; soldiers given {sorted(pt(r).get("exp_army_given") or 0 for r in S)}; all nine in {100*sum((pt(r).get("exp_army_given") or 0)>=9 for r in S)/n:.0f}% (mark 90%); other seats dealt {sum((pt(r).get("exp_army") or 0)>0 for r in A if r["player_target"]!="domination")}')
    print('  plan conquest',{t:f'{100*sum(posture(r,t)=="conquest" for r in S)/n:.0f}%' for t in(70,74,76,80,90,100,120)})
    w=[first(r) for r in S]; print('  war before t75, t100:',*(f'{100*sum(bool(x) and x<t for x in w)/n:.0f}%' for t in(75,100)),' starts',sorted(x for x in w if x)[:40])
    print('  taken t100',m(lambda r:r['cities_taken_100']),'end',m(lambda r:r['cities_taken']),'lost',m(lambda r:r['cities_lost']),'| pillages',m(lambda r:r['pillages'] or 0),'| killed, lost',m(lambda r:r['units_killed']),m(lambda r:r['units_lost']),'| seats with 1+, 3+ taken by t100',sum(r['cities_taken_100']>=1 for r in S),sum(r['cities_taken_100']>=3 for r in S))
    print('  fighters',{t:m(lambda r:tr(r,t,'fighters')) for t in(60,70,80,90,100)},'walled cities',{t:m(lambda r:tr(r,t,'walled')) for t in(80,100)},'treasury',{t:m(lambda r:tr(r,t,'treasury')) for t in(70,80,100)})
    for k in('military_engineering','metal_casting','ballistics','siege_tactics','industrialization','chemistry','steel','combustion','flight'):
        v=[pt(r)['sptech:'+k] for r in A if 'sptech:'+k in pt(r)]
        if v: print(f'  {k:21s} had by {100*len(v)/len(A):.0f}% of all seats, turn {q(v,.1)} {q(v,.5)} {q(v,.9)}')
