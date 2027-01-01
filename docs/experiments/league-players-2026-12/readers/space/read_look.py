#!/usr/bin/env python3
"""read_look.py ROWS: where the turns go between Rocketry and landing, from the sp{turn}:NAME records."""
import json,sys,statistics as st,collections
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game']
P=lambda r,k:r['project_turns'].get(k)
g=lambda r,t,k:(lambda v:0.0 if v is None else (v-10000)/10)(P(r,f'sp{t}:{k}'))
q=lambda v:(lambda v:[v[len(v)*i//10] for i in (1,3,5,7,9)])(sorted(v)) if v else None
L=['launch_earth_satellite','launch_moon_landing','launch_mars_colony','exoplanet_expedition']
TECH={'launch_moon_landing':'satellites','launch_mars_colony':'nanotechnology','exoplanet_expedition':'smart_materials'}
A=[r for r in R if P(r,L[3])]; W=[r for r in A if r['win'] and r['victory']=='science']
print(len(R),'seats,',len(A),'launched the last ship,',len(W),'landed first')
for n,G in (('all that launched',A),('winners',W)):
    e=lambda r:P(r,L[3])
    print('==',n,'on the turn the last ship leaves:')
    for k in ('pads','pad_made','best_pad','best_city','made','pad_woods','pad_routes','builders','charges'): print(f'   {k:10s}',q([round(g(r,e(r),k)) for r in G]))
    for d in range(1,8):
        H=[r for r in G if P(r,f'sp{e(r)+d}:made') is not None]
        if H: print(f'   +{d} turns: {len(H)} seats, stations {st.mean(g(r,e(r)+d,"stations")+g(r,e(r)+d,"lagrange") for r in H):.1f}, light years {st.mean(g(r,e(r)+d,"light_years") for r in H):.1f}, cities on the ship {st.mean(g(r,e(r)+d,"ship_cities") for r in H):.1f}, their Production {st.mean(g(r,e(r)+d,"at_ship") for r in H):.0f} of {st.mean(g(r,e(r)+d,"made") for r in H):.0f}')
    o=[P(r,'sptech:offworld_mission')-e(r) for r in G if P(r,'sptech:offworld_mission')]; print('   Offworld Mission after the launch',q(o),f'known in {len(o)} of {len(G)}')
print('== waits for each launch (all that launched)')
for a,b in zip(L,L[1:]):
    t=TECH[b]; ready=[(r,max(P(r,a),P(r,'sptech:'+t))) for r in A if P(r,'sptech:'+t)]
    left=[]; idle=[]; best=[]
    for r,s in ready:
        span=range(s,P(r,b)); idle.append(sum(1 for x in span if g(r,x,'at_ship')==0)); 
        for x in span:
            if g(r,x,'best_city'): best.append(g(r,x,'best_pad')/g(r,x,'best_city'))
    print(f'   {b}: turns from ready to done',q([P(r,b)-s for r,s in ready]),'of them nobody at work',q(idle),'best pad city / best city',q([round(x,2) for x in best]))
print('== what the cities make while Mars and the last ship are built (share of Production)')
S=collections.Counter()
for r in A:
    for t in range(P(r,L[1]),P(r,L[3])):
        for k in r['project_turns']:
            if k.startswith(f'sp{t}:at:'): S[k.split(':at:')[1]]+=g(r,t,'at:'+k.split(':at:')[1])
n=sum(S.values()); print('   ',{k:f'{v/n:.0%}' for k,v in S.most_common()})
