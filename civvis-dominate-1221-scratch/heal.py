# how our units heal between turns, by whose land they stand on
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
U=json.load(open('/Users/civvis/CIVVIS/data/units.json')); T=collections.defaultdict(C); ex=0
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    prev=None; own={}; fought=set(); terr={}; pillaged=set()
    for l in open(f,errors='replace'):
        if '"plots"' in l and '"kind": "tiles' in l:
            e=json.loads(l)
            for p in (e['plots'] if isinstance(e['plots'],list) else []): own[p['x'],p['y']]=p.get('o')
            continue
        if '"kind": "combat"' in l:
            e=json.loads(l)
            for s in ('attacker','defender'):
                d=e.get(s) or {}
                if d.get('player')==0 and d.get('type')=='unit': fought.add(d['id'])
            continue
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if prev and e['turn']==prev[0]: prev=(e['turn'],{u['id']:u for u in e['units']},{(c['x'],c['y']) for c in e['cities']},e['policies'],e.get('pantheon')); continue
        if prev and e['turn']==prev[0]+1:
            for u in e['units']:
                p=prev[1].get(u['id']); k=u['kind'][5:].lower()
                if not p or p['hp']>=100 or u['id'] in fought or (p['x'],p['y'])!=(u['x'],u['y']) or len(u['promotions'] or [])!=len(p['promotions'] or []) or (U.get(k) or {}).get('class')!='military' or p.get('moves')!=p.get('max_moves') and False: continue
                d=u['hp']-p['hp']
                if u['hp']>=100 and d<40: continue   # topped up: the rate is not shown
                o=own.get((u['x'],u['y'])); z='city' if (u['x'],u['y']) in prev[2] else 'ours' if o==0 else 'nobody' if o in (None,-1) else 'other'
                T[(U[k].get('domain') or 'land'),z][d]+=1
        prev=(e['turn'],{u['id']:u for u in e['units']},{(c['x'],c['y']) for c in e['cities']},e['policies'],e.get('pantheon')); fought=set()
for k,v in sorted(T.items()): print(k,sum(v.values()),v.most_common(10))
