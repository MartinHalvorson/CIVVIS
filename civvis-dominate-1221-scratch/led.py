import sys,json,os
sys.path.insert(0,'tools'); import civ6_yield_drift as y
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; B=S+'all/target/ci/civvis_orders'; R=os.path.expanduser('~/civvis-civ6-runs/control/')
rank={r[0]:r for r in json.load(open(S+'rank-all.json'))}
who,city=sys.argv[1:3]; r=rank['LEADER_'+who]; t=int(sys.argv[3]) if len(sys.argv)>3 else r[2][-1][0]
st=y.load_states(R+r[1]); s=st[t]; d=y.dump_mirror(B,R+r[1],t)
for x in y.city_comparisons(s,d):
    if x['name'].startswith(city):
        m=x['model']; print({k:v for k,v in m.items() if k!='ledger'}); L=m.get('ledger') or {}
        for k,v in L.items(): print(k, json.dumps(v)[:1500])
        print('HOST',x['host'].get('buildings'),x['host'].get('specialists'),json.dumps(x['host'].get('districts'))[:1500])
print('GP',json.dumps(s.get('great_people_used') or s.get('gp_history') or [k for k in s if 'great' in k.lower() or 'gp' in k.lower()])[:800])
