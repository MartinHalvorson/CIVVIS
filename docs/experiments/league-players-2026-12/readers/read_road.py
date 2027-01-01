"""read_road.py FILE...: when each step of the space race came, for Science winners and for the best Science seat that lost."""
import json,sys,collections,statistics as S
T=['rocketry','satellites','nanotechnology','smart_materials','offworld_mission']
P=['launch_earth_satellite','launch_moon_landing','launch_mars_colony','exoplanet_expedition']
def med(x): return f"{S.mean(x):6.1f} ({len(x)})" if x else '   -'
for f in sys.argv[1:]:
    G=collections.defaultdict(list)
    for l in open(f+'.jsonl'):
        r=json.loads(l)
        if r.get('kind')=='game': G[r['seed']].append(r)
    W=[x for g in G.values() for x in g if x['win'] and x['victory']=='science']
    print(f,len(W),'Science wins; win turn',round(S.mean(w['turn'] for w in W),1))
    k=lambda w,n:w['project_turns'].get(n)
    print('  step                 learned/standing   start      landed   | turns known before start, turns building')
    for i,(t,p) in enumerate(zip(T,P)):
        L=[k(w,'tech:'+t) for w in W if k(w,'tech:'+t)]; A=[k(w,'start:'+p) for w in W if k(w,'start:'+p)]; D=[k(w,p) for w in W if k(w,p)]
        wait=[k(w,'start:'+p)-max(k(w,'tech:'+t),k(w,P[i-1]) if i and k(w,P[i-1]) else 0) for w in W if k(w,'start:'+p) and k(w,'tech:'+t)]
        prev=[k(w,P[i-1])-k(w,'tech:'+t) for w in W if i and k(w,P[i-1]) and k(w,'tech:'+t)]
        b=[k(w,p)-k(w,'start:'+p) for w in W if k(w,p) and k(w,'start:'+p)]
        r=[k(w,'rate:'+p) for w in W if k(w,'rate:'+p)]
        print(f"  {p:24}{med(L)} {med(A)} {med(D)} | idle {med(wait)} build {med(b)} city Production {med(r)} | tech known before previous launch landed by {med(prev)}")
    print('  offworld_mission learned',med([k(w,'tech:offworld_mission') for w in W if k(w,'tech:offworld_mission')]),' first laser start',med([v for w in W for n,v in w['project_turns'].items() if n=='start:terrestrial_laser_station']))
    for n in(1,2,3): print(f'  Spaceport {n}',med([k(w,f'pads:{n}') for w in W if k(w,f'pads:{n}')]))
    first=[]
    need=['smart_materials','nanotechnology','satellites','rocketry']
    for w in W:
        q=w['project_turns']; e=k(w,'tech:smart_materials')
        if e: first.append(sum(1 for n,v in q.items() if n.startswith('tech:') and v<=e))
    print('  technologies known when smart_materials was learned',med(first))
