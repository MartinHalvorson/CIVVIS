"""read_look.py ROWS: the look's four questions (PREREG "WHAT LATE PRODUCTION AND GOLD GO INTO"). Says no win rate."""
import json,sys,collections
R=[json.loads(l) for l in open(sys.argv[1])]; R=[r for r in R if r.get('kind')=='game']
S=[r for r in R if r.get('player_target') in('science','civvis') and any(k.startswith('exp_led:') for k in (r.get('project_turns') or {}))]
seeds=sorted({r['seed'] for r in R}); end={r['seed']:r['turn'] for r in R}; n=len(S)
print('tables',len(seeds),'racers',n,'median end',sorted(end.values())[len(end)//2])
WASTE={'sewer','zoo','stadium','bank','stock_exchange','walls','medieval_walls','renaissance_walls','amphitheater','art_museum','archaeological_museum','broadcast_center','lighthouse','shipyard','seaport','aquatics_center','ferris_wheel','aquarium','monument','market','hangar','airport','food_market','shopping_mall','temple','shrine','cathedral','flood_barrier'}
CIV={'builder','settler','trader','spy','archaeologist','naturalist','military_engineer'}
def bucket(kind,name):
    if kind=='building': return 'waste building' if name in WASTE else ('power or zone' if 'plant' in name or name in('workshop','factory','electronics_factory') else ('science building' if name in('library','university','research_lab','madrasa','navigation_school') else 'other building'))
    if kind=='unit': return 'civilian: '+name if name in CIV else 'soldier'
    if kind=='project': return 'space project' if name.startswith(('launch','exoplanet','lagrange','terrestrial')) else 'project: '+name
    if kind=='district': return 'district: '+(name if name in('spaceport','campus') else 'other')
    return kind
for how in ('made','gold'):
    for band in ('100','120','250'):
        c=collections.Counter(); d=collections.Counter()
        for r in S:
            for k,v in r['project_turns'].items():
                if k.startswith(f'exp_led:{band}:{how}'):
                    _,_,h,kind,name=k.split(':',4); b=bucket(kind,name) if h==how else h; c[b]+=v; d[(h if h!=how else kind)+':'+name]+=v
        tot=sum(c.values()) or 1
        print(f'\n{how} up to t{band}: {tot/n:.0f} a seat'); print('  ',', '.join(f'{b} {100*v/tot:.1f}%' for b,v in c.most_common(16))); print('   most:',', '.join(f'{b} {v/n:.0f}' for b,v in d.most_common(28)))
SP=['robert_goddard','sergei_korolev','wernher_von_braun','carl_sagan','stephanie_kwolek']
print('\nspace people')
for p in SP:
    first={}; price={}; got={}
    for r in S:
        for k,v in r['project_turns'].items():
            if k.startswith('gpo') and k.endswith(':on:'+p):
                t=int(k[3:].split(':')[0]); first[r['seed']]=min(t,first.get(r['seed'],999)); price[r['seed']]=v
    for r in R:
        t=(r.get('project_turns') or {}).get('gp:'+p)
        if t: got[r['seed']]=(t,r['player_target'])
    f=sorted(first.values()); q=sorted(price.values())
    print(f'  {p:20s} seen in {len(f)} tables, by t130 {sum(t<=130 for t in f)}, first seen median {f[len(f)//2] if f else None}, price {q[len(q)//2] if q else None}; taken in {len(got)}:',collections.Counter(w for _,w in got.values()).most_common(6),sorted(t for t,_ in got.values())[:12])
print('\non offer and banked (racers)')
for t in range(60,146,5):
    for kind in('engineer','scientist'):
        v=[r['project_turns'] for r in S if f'gpo{t}:{kind}:held' in r['project_turns']]
        if not v: continue
        on=collections.Counter(k.split(':on:')[1] for p in v for k in p if k.startswith(f'gpo{t}:{kind}:on:')); pr=[x for p in v for k,x in p.items() if k.startswith(f'gpo{t}:{kind}:on:')]
        m=lambda w:sum(p[f'gpo{t}:{kind}:{w}'] for p in v)/len(v)
        print(f'  t{t} {kind:9s} seats {len(v):3d} held {m("held"):6.0f} a turn {m("a_turn"):5.1f} price {sum(pr)/max(1,len(pr)):6.0f}  ',', '.join(f'{a} {b}' for a,b in on.most_common(4)))
c=collections.Counter(k[3:] for r in S for k in r['project_turns'] if k.startswith('gp:')); print('\npeople a racer recruits:',sum(c.values())/n,c.most_common(20))
