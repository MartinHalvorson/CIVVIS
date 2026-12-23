# origin.py: per route, what the origin (or destination) city owns, beside what the game paid
import json,sys,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
w=sys.argv[1]; T={}; seen=set(); keys=collections.Counter()
for l in open(S+'logs/'+rank[w][1]+'/events.jsonl',errors='replace'):
    if '"kind": "tiles"' in l:
        for p in json.loads(l)['plots']: T[(p['x'],p['y'])]=p; keys.update(p.keys())
    elif '"kind": "state"' in l:
        s=json.loads(l)
        if s.get('kind')!='state': continue
        C={(c['x'],c['y']):c for c in s['cities']}
        for r in s.get('trade_routes') or []:
            o=(r['origin_x'],r['origin_y']); d=(r['destination_x'],r['destination_y']); v={k:x for k,x in r['yields'].items() if x}
            own=lambda c:[p for p in T.values() if p.get('oc')==C[c]['id']] if c in C else []
            O,D=own(o),own(d); res=[p.get('r') for p in O if p.get('r')]; mt=sum('MOUNTAIN' in (p.get('t') or '') for p in O)
            cp=sum((p.get('im') or p.get('imp') or '') in('IMPROVEMENT_CAMP','IMPROVEMENT_PASTURE') for p in D)
            k=(o,d,str(v),len(res),mt,cp)
            if k in seen: continue
            seen.add(k); print(s['turn'],C.get(o,{}).get('name'),'->',C.get(d,{}).get('name'),v,'| origin tiles',len(O),'resources',len(res),'mountains',mt,'| dest camps+pastures',cp)
