import sys,json
sys.path.insert(0,'tools'); import civ6_yield_drift as y, os
B=os.path.expanduser('~/CIVVIS/target/release/civvis_orders'); R=os.path.expanduser('~/civvis-civ6-runs/control/')
run,turn=sys.argv[1],int(sys.argv[2]); want=sys.argv[3].split(','); lim=int(sys.argv[4]) if len(sys.argv)>4 else 4
st=y.load_states(R+run); s=st[turn]; d=y.dump_mirror(B,R+run,turn)
print({k:s.get(k) for k in('government','policies','era','age','golden_age','pantheon','religion','beliefs')}); 
rows=y.city_comparisons(s,d)
print(type(rows[0]), list(rows[0])[:20] if isinstance(rows[0],dict) else str(rows[0])[:300])
json.dump([rows,d.get('cities'),s.get('cities')],open('/private/tmp/claude-501/s/925671207554/scratchpad/gap.json','w'))
