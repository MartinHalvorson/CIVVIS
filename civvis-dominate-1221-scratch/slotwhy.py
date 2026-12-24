import json,re,collections
exec(open('slotsweep.py').read().split("R=collections")[0])
import glob
for f in sorted(glob.glob('logs/*/events.jsonl')):
    gov={}; rb={}; con={}; wond={}; civ=None; K=collections.Counter()
    for l in open(f,errors='replace'):
        if civ is None:
            m=re.search(r'"(?:leader|leader_type|our_leader|civ)": "(CIVILIZATION_[A-Z_]+)"',l); civ=m.group(1)[13:] if m else None
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']; gov.setdefault(t,(e.get('government') or '').replace('GOVERNMENT_','').lower())
            wond[t]=[w if isinstance(w,str) else str(w.get('type')) for c in e['cities'] for w in (c.get('wonders') or [])]
            for k,v in e.items():
                if 'congress' in k or 'resolution' in k:
                    s=json.dumps(v)
                    if 'IDEOLOGY' in s.upper():
                        i=s.upper().find('IDEOLOGY'); con[t]=(k,s[max(0,i-150):i+170])
        elif '"policy_deck_readback"' in l:
            e=json.loads(l); s=e.get('slots') or []
            if s and all('slot_type' in x for x in s): rb[e['turn']]=(collections.Counter(x['slot_type'][5:].lower() for x in s),e.get('requested_turn'))
    for t,(c,rq) in rb.items():
        g=gov.get(t) or gov.get(t-1)
        if not g: continue
        h=tuple(c.get(k,0) for k in ('military','economic','diplomatic','wildcard')); d=tuple(a-b for a,b in zip(h,model(g)))
        if d!=(0,0,0,0) and civ not in ('POLAND','MONGOLIA'):
            near={k:gov.get(k) for k in range(t-3,t+3)}
            alt=[(k,v) for k,v in near.items() if v and model(v)==h]
            print(civ,t,g,d,'| fits government of nearby turn' if alt else '|',alt[:1],'| forbidden city' if any('FORBIDDEN' in w for w in wond.get(t,[])) else '','| ideology:',con.get(t,('-',''))[1][:230] if not alt else '')
