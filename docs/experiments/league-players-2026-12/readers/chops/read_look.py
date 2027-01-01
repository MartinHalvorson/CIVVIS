#!/usr/bin/env python3
"""read_look.py ROWS: whether the seats dealt the last chops clear their woods into the last ship, and what holds the Colosseum up."""
import json,sys,statistics as st,collections
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game']
P=lambda r,k:r['project_turns'].get(k); n=lambda r,k:P(r,k) or 0
g=lambda r,t,k:(lambda v:0.0 if v is None else (v-10000)/10)(P(r,f'sp{t}:{k}'))
q=lambda v:[round(sorted(v)[len(v)*i//10],1) for i in (1,3,5,7,9)] if v else None
def dealt(r): return n(r,'exp_last_chops')>0
S=[r for r in R if (r.get('target') or r.get('goal') or '') in ('science','civvis','')] or R
for name,G in (('dealt the chops',[r for r in R if dealt(r)]),('others that raced',[r for r in R if not dealt(r)])):
    A=[r for r in G if P(r,'exoplanet_expedition')]
    paid=[sum(n(r,f'exp_chopped_{k}') for k in ('exoplanet_expedition','lagrange_laser_station','terrestrial_laser_station')) for r in A]
    print(f'== {name}: {len(G)} seats, {len(A)} launched the last ship')
    print('   Production cleared into the last ship and stations',q(paid),'into the last ship alone',q([n(r,'exp_chopped_exoplanet_expedition') for r in A]))
    e=lambda r:P(r,'exoplanet_expedition')
    for k in ('pad_woods','pad_mills','charges','royal','fed'): print(f'   {k} when it leaves',q([g(r,e(r),k) for r in A]))
    wait=[e(r)-max(P(r,'launch_mars_colony'),P(r,'sptech:smart_materials')) for r in A if P(r,'sptech:smart_materials')]; print('   turns from ready to leaving',q(wait))
    print('   fed turns, Moon to last ship',q([sum(g(r,t,'fed')>0 for t in range(P(r,'launch_moon_landing'),e(r)+1)) for r in A]))
C=[r for r in R if n(r,'exp_colosseum')]; why=collections.Counter(); most=collections.Counter()
for r in C:
    k={x[8:]:v for x,v in r['project_turns'].items() if x.startswith('col:why:')}; why.update(k)
    if k and sum(k.values())>=6: most[max(k,key=k.get)]+=1
print('== the Colosseum:',len(C),'claim seats; turns by reason',why.most_common(14)); print('   seats held up 6 turns or more, by their main reason',most.most_common(12))

H=[r for r in R if n(r,'exp_hub')]; O=[r for r in R if not n(r,'exp_hub') and r['player_target'] in ('science','civvis')]
a=lambda r,t,k:(lambda v:0.0 if v is None else (v-10000)/10)(P(r,f'am{t}:{k}'))
print('== the route hub:',len(H),'dealt,',len(O),'other Science and free seats')
for t in (40,60,80,100,120):
    row=lambda G:{'title':round(100*st.mean(a(r,t,'title:pingala:domestic_trade')>0 for r in G)),**{k:round(st.mean(a(r,t,'route:'+k) for r in G),1) for k in ('into_one_city','food','production','science','gold')},'titles':round(st.mean(sum((v-10000)/10 for x,v in r['project_turns'].items() if x.startswith(f'am{t}:gov:')) for r in G),1)}
    print('  ',t,'dealt',row(H)); print('  ',t,'other',row(O))
c=collections.Counter(x.split(':',2)[2] for r in O for x in r['project_turns'] if x.startswith('am80:title:')); print('   titles of the others at t80',{k:f'{v/len(O):.0%}' for k,v in c.most_common(14)})
