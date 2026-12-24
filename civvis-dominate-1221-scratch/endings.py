import json,glob
# last turns of every game a rival won by conquest, or we were eliminated in
for d in sorted(glob.glob('logs/*')):
    try: s=json.load(open(d+'/summary.json'))
    except Exception: continue
    o=s.get('outcome') or {}
    if not((o.get('victory_type')=='VICTORY_CONQUEST' and not o.get('won')) or o.get('kind')=='defeat'): continue
    who=None; hist=[]; last=None; maj=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if who is None and '"kind": "seat"' in l: who=(json.loads(l).get('leader') or '')[7:]
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e.get('frame') or e['turn']==last: continue
            last=e['turn']; cap=[c for c in e['cities'] if c.get('is_capital') or c.get('capital')]
            hist.append((last,len(e['cities']),sum(1 for u in e['units'] if u.get('kind') not in('UNIT_SETTLER','UNIT_BUILDER','UNIT_TRADER','UNIT_MISSIONARY','UNIT_APOSTLE')), min((c.get('hp',c.get('health',c.get('damage',-1))) or 0) for c in e['cities']) if e['cities'] else None))
            rv=e.get('rivals') or e.get('players') or e.get('majors'); maj=len(rv) if hasattr(rv,'__len__') else maj
    print(d[-16:],(who or '?')[:18].ljust(18),o.get('victory_type') or 'defeat','end',o.get('turn'),'rivals',maj,'| (turn,cities,army) ',[h[:3] for h in hist[-1:]+[h for h in hist if h[0] in(30,50,70)]], 'lost',len((s.get('combat') or {}).get('city_losses',[])))
