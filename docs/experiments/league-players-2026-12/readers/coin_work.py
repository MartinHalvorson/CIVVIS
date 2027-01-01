#!/usr/bin/env python3
"""coin_work.py ROWS BIT GOALS KEY...: a coin's effect inside the table (errors by table) on seats of GOALS (comma list or all).
KEY: win, boosted, own (Eurekas the seat's Library paid), held, trace:FIELD@TURN, am:NAME@TURN; amenity rows are (v-10000)/10. IF=BIT keeps seats with that bit."""
import json,math,sys,collections,os
def bits(seed,pid):
    x=(seed*16+pid)&(2**64-1)
    x=((x^(x>>30))*0xbf58476d1ce4e5b9)&(2**64-1); x=((x^(x>>27))*0x94d049bb133111eb)&(2**64-1)
    return x^(x>>31)
def val(r,k):
    if k=='win': return 100*r['win']
    if k=='boosted': return r['techs_boosted']
    if k=='own': return r['project_turns'].get('exp_library_own',0)
    if k=='held': return 100*r['project_turns'].get('exp_library_held',0)
    kind,rest=k.split(':',1); f,t=rest.rsplit('@',1); t=int(t)
    if kind=='trace': return next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0)
    v=r['project_turns'].get(f'am{t}:{f}'); return 0 if v is None else (v-10000)/10
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game']; b=int(sys.argv[2]); goals=sys.argv[3].split(',')
R=[r for r in R if goals==['all'] or r['player_target'] in goals]
if os.environ.get('IF'): R=[r for r in R if bits(r['seed'],r['seat'])>>int(os.environ['IF'])&1]
T=collections.defaultdict(list)
for r in R: r['c']=bits(r['seed'],r['seat'])>>b&1; T[r['seed']].append(r)
print(sys.argv[3],len(R),'seats')
for k in sys.argv[4:]:
    num=den=0; D=[]
    for g in T.values():
        n=len(g); v=[float(val(r,k)) for r in g]; mx=sum(r['c'] for r in g)/n; my=sum(v)/n
        D.append([(r['c']-mx,w-my) for r,w in zip(g,v)]); num+=sum(a*w for a,w in D[-1]); den+=sum(a*a for a,_ in D[-1])
    e=num/den; s=math.sqrt(sum(sum(a*(w-e*a) for a,w in t)**2 for t in D))/den; m=[sum(val(r,k) for r in R if r['c']==c)/max(1,sum(r['c']==c for r in R)) for c in (0,1)]
    print(f'  {k:28s} without {m[0]:7.2f} with {m[1]:7.2f}  effect {e:+.2f} (error {s:.2f}, z {e/s if s else 0:+.1f})')
