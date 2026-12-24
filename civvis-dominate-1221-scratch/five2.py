import json,collections
from five import states,load
print('== Kublai boosts'); prev=None
for e in states('165539'):
    b=(set(e.get('boosted_techs') or []),set(e.get('boosted_civics') or []))
    routes=[(r.get('destination_owner',r.get('dest_owner')),r.get('turns_left',r.get('turns_remaining'))) for r in (e.get('trade_routes') or [])] if isinstance(e.get('trade_routes'),list) else e.get('trade_routes')
    if prev and (len(b[0]-prev[0]) and len(b[1]-prev[1])): print(e['turn'],b[0]-prev[0],b[1]-prev[1],routes)
    prev=b
s=list(states('165539')); print(json.dumps((s[60].get('trade_routes') or s[100].get('trade_routes')))[:600])
print('== Eleanor cities'); prev=None
for e in states('121758'):
    c={x.get('name'):(x.get('original_owner'),x.get('owner_history')) for x in e['cities']}
    if prev is not None and set(c)!=set(prev): print(e['turn'],'gained',set(c)-set(prev),'lost',set(prev)-set(c))
    prev=c
e=list(states('121758'))[150]; print(sorted(e['cities'][0])); 
rc=e['rivals'][0].get('cities'); print(json.dumps(rc)[:700])
print('gw',[(x['name'],x.get('great_works')) for x in e['cities']][:4])
print('== Jadwiga'); prev=None
for e in states('103440'):
    c={x.get('name') for x in e['cities']}
    if prev is not None and c!=prev: print(e['turn'],'gained',c-prev,'lost',prev-c)
    prev=c
