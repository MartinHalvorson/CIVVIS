import json,glob,collections,sys
from five import states
T=(40,60,80,100,120,140)
agg={t:collections.defaultdict(list) for t in T}
reasons=collections.Counter()
for d in sorted(glob.glob('logs/*Z')):
    g=d.split('T')[-1][:-1]
    try: S={e['turn']:e for e in states(g)}
    except Exception as x: continue
    for t in T:
        e=S.get(t) or S.get(t+1)
        if not e or not e['cities']: continue
        a=agg[t]; cs=e['cities']
        mult=[c.get('happiness_yield_mult') for c in cs if c.get('happiness_yield_mult') is not None]
        a['cities'].append(len(cs)); a['pop'].append(sum(c['pop'] for c in cs)); a['sci'].append(e.get('science_per_turn') or sum((c.get('yields') or {}).get('science',0) for c in cs)); a['cul'].append(sum((c.get('yields') or {}).get('culture',0) for c in cs))
        for m in mult: a['mult'].append(m)
        for c in cs:
            am=c.get('amenities'); need=c.get('amenities_needed')
            if am is None or need is None: continue
            a['gap'].append(am-need); a['need'].append(need)
            for k in ('luxuries','entertainment','civics','districts','improvements','religion','great_people','city_states','war_weariness','bankruptcy','starting_era'):
                v=c.get('amenities_'+k); a['k_'+k].append(v or 0)
        ds=[(x.get('type') if isinstance(x,dict) else x) for c in cs for x in (c.get('districts') or [])]
        a['ent'].append(sum('ENTERTAIN' in str(x) or 'WATER_ENT' in str(x) or 'HIPPODROME' in str(x) for x in ds)/len(cs)); a['theater'].append(sum('THEATER' in str(x) or 'ACROPOLIS' in str(x) for x in ds)/len(cs)); a['campus'].append(sum('CAMPUS' in str(x) or 'SEOWON' in str(x) or 'OBSERVATORY' in str(x) for x in ds)/len(cs))
        lc=e.get('luxury_counts'); a['lux'].append(len([1 for v in (lc or {}).values() if v]) if isinstance(lc,dict) else len(lc or []))
        a['gold'].append(e.get('gold') or 0)
m=lambda x: round(sum(x)/len(x),2) if x else None
for t in T:
    a=agg[t]; n=len(a['cities']); mu=collections.Counter(a['mult'])
    print('t',t,'games',n,{k:m(v) for k,v in a.items() if k not in('mult',)}); print('   yield multipliers',[(k,round(v/max(1,len(a['mult'])),2)) for k,v in sorted(mu.items())])
