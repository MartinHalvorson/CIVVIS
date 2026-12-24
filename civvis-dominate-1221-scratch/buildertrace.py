import json,sys
S='/Users/civvis/civvis-dominate-1221-scratch/'
r,uid,a,b=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4]); seen=set(); out=[]; O={}
for l in open(S+f'logs/civvis-t12-{r}/events.jsonl',errors='replace'):
    if '"favor_sources"' in l:
        e=json.loads(l); t=e['turn']
        if t in seen or not a<=t<=b: continue
        seen.add(t); u=next((u for u in e['units'] if u['id']==uid),None)
        if u:
            foes=[(h.get('kind','')[5:],h['x'],h['y']) for h in (e.get('hostiles') or e.get('enemies') or []) if abs(h['x']-u['x'])<=4 and abs(h['y']-u['y'])<=4]
            out.append((t,(u['x'],u['y']),u['activity'],u['moves'],u['build_charges'],foes[:4]))
    elif f'"subject": {uid},' in l:
        e=json.loads(l)
        if a<=e.get('turn',-1)<=b: O.setdefault(e['turn'],[]).append((e['kind'],e.get('verb') or e.get('op') or '',{k:e[k] for k in('x','y','why','reason','note') if k in e}))
for o in out: print(*o,O.get(o[0],''))
