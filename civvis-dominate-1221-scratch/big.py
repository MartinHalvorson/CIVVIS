import json,sys,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}; rows=json.load(open(S+'left.json'))
for a in sys.argv[1:]:
    w,k,n=a.split(':'); st=y.load_states(S+'logs/'+rank[w][1]); print('=====',w,k, 'policies',st[max(st)].get('policies'))
    R=[r for r in rows if r[0]==w and abs(r[3].get(k,0))>.45]; per=collections.Counter(round(r[3][k]) for r in R); print('deltas',sorted(per.items()),'turns',sorted(collections.Counter(r[1] for r in R).items()))
    for w_,t,c,d in sorted(R,key=lambda r:-abs(r[3][k]))[:int(n)]:
        x=next(z for z in st[t]['cities'] if z['name']==c)
        print(f"t{t} {c} pop {x['pop']} model-host {d[k]:.1f} host {x['yields'].get(k)} |",(x['yield_sources'].get(k) or '').replace('\n',' ')[:330])
