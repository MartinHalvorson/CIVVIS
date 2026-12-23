import json,os
p=os.path.expanduser('~/civvis-civ6-runs/control/civvis-t12-20261222T103440Z/events.jsonl')
for l in open(p,errors='replace'):
    if 'rophet' not in l and 'PROPHET' not in l and '"gp"' not in l: continue
    try:e=json.loads(l)
    except Exception: continue
    t=e.get('turn') or 0
    if not 56<=t<=74: continue
    if e.get('kind')=='state':
        u=[x for x in e['units'] if 'PROPHET' in str(x.get('kind'))]
        if e.get('frame')==0: print(t,'state',[(x['x'],x['y'],x.get('moves')) for x in u],[(c['name'],c['x'],c['y'],[ (d.get('type'),d.get('x'),d.get('y'),d.get('pillaged'),d.get('complete')) for d in c.get('districts') or [] if 'HOLY' in str(d) or 'LAVRA' in str(d)]) for c in e['cities']][:4] if t in (57,60,69,72) else '')
    else: print(t,json.dumps(e)[:330])
