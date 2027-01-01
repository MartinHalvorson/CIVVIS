#!/usr/bin/env python3
"""read_routes.py ROWS COIN: where the routes of the seats dealt COIN go and what they bring, against the other Science and free seats. No win rate."""
import json,sys,math,statistics as st
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game' and r['player_target'] in ('science','civvis')]
coin=sys.argv[2]
a=lambda r,t,k:(lambda v:0.0 if v is None else (v-10000)/10)(r['project_turns'].get(f'am{t}:{k}'))
D=[r for r in R if r['project_turns'].get(coin)]; O=[r for r in R if not any(r['project_turns'].get(c) for c in ('exp_hub','exp_allied','exp_setups'))]
print(coin,len(D),'dealt,',len(O),'without a route or zone rule; Traders moved',round(st.mean(r['project_turns'].get('exp_traders_moved',0) or 0 for r in D),1))
KEYS=('route:n','route:home','route:starts','route:into_one_city','route:to_the_title','route:to_a_partner','route:food','route:production','route:science','route:gold','card:wisselbanken','card:merchant_confederation','allies','title:pingala:domestic_trade')
if coin=='exp_setups': KEYS=('n:industrial_zone','ad:industrial_zone:now','zone:held','zone:open','n:aqueduct','n:dam','n:coal_power_plant','n:campus','cities')
for t in (60,80,100,120):
    print('turn',t)
    for k in KEYS:
        d,o=[a(r,t,k) for r in D],[a(r,t,k) for r in O]
        if not any(d) and not any(o): continue
        e=math.sqrt(st.variance(d)/len(d)+st.variance(o)/len(o)); m=st.mean(d)-st.mean(o)
        print(f'   {k:32s} dealt {st.mean(d):7.2f}  others {st.mean(o):7.2f}  {m:+6.2f} (z {m/e if e else 0:+.1f})')
if coin=='exp_setups':
    for t in (80,100,120):
        z=lambda G:sum(a(r,t,'ad:industrial_zone:now') for r in G)/max(1,sum(a(r,t,'n:industrial_zone') for r in G))
        h=lambda G:sum(a(r,t,'zone:held') for r in G)/max(1,sum(a(r,t,'n:industrial_zone') for r in G))
        print(f'turn {t}: points a zone, dealt {z(D):.2f} others {z(O):.2f}; Aqueducts and Dams beside one, dealt {h(D):.2f} others {h(O):.2f}')
    print('moved',st.mean(r['project_turns'].get('exp_setups_moved',0) or 0 for r in D),'begun',st.mean(r['project_turns'].get('exp_setups_begun',0) or 0 for r in D))
