"""read_look.py ROWS...: wars, friends and captures by goal, one block a file. Says no win rate."""
import json,sys,collections
dec=lambda x:(x-10000)/10 if x>=9000 else x
med=lambda v:sorted(v)[len(v)//2] if v else None
for f in sys.argv[1:]:
    R=[r for r in map(json.loads,open(f)) if r.get('kind')=='game']; T={r['seed']:(r['turn'],r['victory']) for r in R}
    print(f'\n{f}: {len(T)} tables, end turn median {med([t for t,_ in T.values()])}, ended by',dict(collections.Counter(v for _,v in T.values())))
    for w in('friends','allies'):
        v={t:[dec((r.get('project_turns') or {})[f'am{t}:{w}']) for r in R if f'am{t}:{w}' in (r.get('project_turns') or {})] for t in(60,80,100,125)}
        print(' ',w,{t:(round(sum(x)/len(x),2),max(x)) for t,x in v.items() if x})
    def first(r):
        t=[x if isinstance(x,int) else (x[0] if isinstance(x,list) else x.get('turn')) for x in (r.get('war_starts') or [])]; return min(t) if t else None
    def posture(r,t):
        c=[a['posture'] for a in r['victory_portfolio']['trace'] if a['turn']<=t]; return c[-1] if c else None
    print('  goal          seats | first war median, share before t100 | taken by t100, at the end | lost by t100, end | killed lost | conquest plan t60 t80 t100 | fighters t80 t100')
    G=collections.defaultdict(list)
    for r in R: G[r['player_target']].append(r); G['ALL'].append(r)
    for g,S in sorted(G.items()):
        n=len(S); w=[first(r) for r in S]; a=lambda k:sum(r.get(k) or 0 for r in S)/n
        tr=lambda t:sum(next((x['fighters'] for x in r['trace'] if x['turn']==t),0) for r in S)/n
        print(f'  {g:12s} {n:4d} | {med([x for x in w if x])} {100*sum(bool(x) and x<100 for x in w)/n:4.0f}% | {a("cities_taken_100"):.2f} {a("cities_taken"):.2f} | {a("cities_lost_100"):.2f} {a("cities_lost"):.2f} | {a("units_killed"):.1f} {a("units_lost"):.1f} |',' '.join(f'{100*sum(posture(r,t)=="conquest" for r in S)/n:3.0f}%' for t in(60,80,100)),f'| {tr(80):.1f} {tr(100):.1f}')
