import json
from five import states,load
print('== Kublai: every boost gain, and the route list'); prev=None; pr=None
for e in states('165539'):
    b=(set(e.get('boosted_techs') or []),set(e.get('boosted_civics') or []))
    r=[(x.get('destination_player'),x.get('destination'),x.get('posts_foreign')) for x in (e.get('trade_routes') or [])]
    if prev:
        g=(sorted(b[0]-prev[0]),sorted(b[1]-prev[1]))
        if g[0] or g[1] or r!=pr: print(e['turn'],*g,'routes',r, 'was' if r!=pr else '')
    prev=b; pr=r
print('== Eleanor: the two cities before they joined')
S=list(states('121758'))
for name,t in (('Esztergom',153),('Óbuda',212)):
    for e in S:
        if t-9<=e['turn']<=t+2:
            for x in e['cities']:
                if x['name']==name: print(e['turn'],name,'OURS loyalty',x.get('loyalty'),x.get('loyalty_per_turn'),'pop',x.get('pop'))
            for r in e['rivals']:
                for c in r.get('cities') or []:
                    if c['name']==name: print(e['turn'],name,'owner',r['player'],r.get('civ'),'war' if r.get('at_war') else 'peace',{k:c.get(k) for k in c if 'loyal' in k or k in('damage','pop')})
