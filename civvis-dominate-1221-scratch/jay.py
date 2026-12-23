import json,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
w,k,a,b=sys.argv[1],sys.argv[2],int(sys.argv[3]),int(sys.argv[4]); run=S+'logs/'+rank[w][1]; st=y.load_states(run); last=None
for t in sorted(st):
    if not a<=t<=b: continue
    try: d=y.dump_mirror(S+'civvis_orders-ten',run,t)
    except Exception as e: print(t,'no dump',str(e)[:80]); continue
    D={(q['x'],q['y']):(q['type'][9:],q['complete'],q['pillaged']) for c in st[t]['cities'] for q in c.get('districts') or []}
    adj=d['strategic_income_host_minus_model'] or {}
    row=(st[t]['strategic_resource_income'].get('RESOURCE_'+k.upper()),adj.get(k,0),[(p['x'],p['y'],p['im'],p['d'],p['df'],D.get((p['x'],p['y'])),p['p']) for p in d['plots'] if p['r']==k and p['own']])
    if row!=last: print(t,'host',row[0],'host-ours',row[1],*row[2],sep=' | ')
    last=row
