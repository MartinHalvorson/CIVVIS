import json,sys,collections
f=sys.argv[1]+'/events.jsonl'; S={}; other=[]
for l in open(f,errors='replace'):
    try: e=json.loads(l)
    except Exception: continue
    if '"favor_sources"' in l and not e.get('frame'): S[e['turn']]=e
    elif 'GOVERNMENT' in l and e.get('kind') in('order_verified','production','build') and len(other)<3: other.append(l[:300])
name=lambda d:(d.get('type') or d.get('district') or d.get('kind')) if isinstance(d,dict) else d
seen={}; prod=collections.defaultdict(list)
for t in sorted(S):
    for c in S[t]['cities']:
        for d in [name(x) for x in c.get('districts') or []]+[name(x) for x in c.get('buildings') or []]:
            if d and ('GOV' in d or 'DIPLO' in d or 'CONSULATE' in d or 'CHANCERY' in d): seen.setdefault((d,c['name']),t)
        p=c.get('producing'); p=name(p) if isinstance(p,dict) else p
        if p and 'GOV' in str(p): prod[(c['name'],str(p))].append(t)
print('stood',seen); print('built over',{k:(v[0],v[-1]) for k,v in prod.items()})
last=None
for t in sorted(S):
    e=S[t]; g=e.get('government')
    if g!=last: print(t,'government',g); last=g
print('envoys',[(t,S[t].get('envoys_free',S[t].get('envoy_tokens'))) for t in sorted(S) if t%20==0])
e=S[max(S)]; print(sorted(k for k in e)[:140])
print(max(S),'suzerain',[(c.get('name') or c.get('civ'),c.get('our_envoys',c.get('envoys')),c.get('suzerain')) for c in (e.get('city_states') or e.get('minors') or [])])
print('levied',[(u['kind'],u.get('levied')) for u in e['units'] if u.get('levied')][:8]); print('districts sample',e['cities'][0].get('districts'))
