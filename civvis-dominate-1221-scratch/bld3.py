# For one game: which host-listed building/policy/etc separates cities by residual
import sys,json,os,re
sys.path.insert(0,'tools'); import civ6_yield_drift as y
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
B=os.path.expanduser('~/civvis-the-board-knows-the-great-people-we-used-3e97/target/ci/civvis_orders'); R=os.path.expanduser('~/civvis-civ6-runs/control/')
rank={r[0]:r for r in json.load(open(S+'rank-gp.json'))}
who,yl=sys.argv[1:3]; r=rank['LEADER_'+who]; t=int(sys.argv[3]) if len(sys.argv)>3 else r[2][-1][0]
st=y.load_states(R+r[1]); s=st[t]; d=y.dump_mirror(B,R+r[1],t); rows=y.city_comparisons(s,d)
print({k:(v if len(str(v))<300 else str(v)[:300]) for k,v in s.items() if k in('government','policies','era_dedications','dedications','great_people','gp_claimed','suzerain','minors_suzerain','age')})
for x in rows:
    src=(x['host'].get('yield_sources') or {}).get(yl) or ''
    tiles=sum(v['yields'].get(yl,0) for v in (x['model'].get('ledger') or {}).get('tiles',[])); 
    print(f"{x['name'][:14]:14} {x['delta'][yl]:6.1f} pop {x['host'].get('pop')} model {x['model']['model_yields'][yl]:.1f} modeltiles {tiles:.0f} | {src.replace(chr(10),';')[:330]}")
