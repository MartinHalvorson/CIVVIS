"""Turns of its own science (or culture) each missed boost would have saved a seat, by kind of trigger."""
import json,sys,collections,statistics as S
from pathlib import Path; B=str(Path(__file__).resolve().parents[4])+'/'
D={k:json.load(open(B+f'data/{k}s.json')) for k in('tech','civic')}
rows=[r for l in open(sys.argv[1]) for r in [json.loads(l)] if r.get('kind')=='game' and r['player_target'] in('science','civvis','domination')]
def at(tr,t,key):
    p=[x for x in tr if x['turn']<=t] or tr[:1]; n=[x for x in tr if x['turn']>t]
    if not n: return max(1,p[-1][key])
    a,b=p[-1],n[0]; return max(1,a[key]+(b[key]-a[key])*(t-a['turn'])/max(1,b['turn']-a['turn']))
tot=collections.defaultdict(float); miss=collections.Counter(); late20=collections.Counter(); turn=collections.defaultdict(list)
for r in rows:
    q=r['project_turns']
    for kind,spec in D.items():
        for node,v in spec.items():
            if f'short:{node}' in q:
                t=q[f'{kind}:{node}']; tot[kind,node]+=.4*v['cost']/2/at(r['trace'],t,'science' if kind=='tech' else 'culture')
                miss[kind,node]+=1; turn[kind,node].append(t); late20[kind,node]+= f'late:{node}' in q and q[f'late:{node}']-t<=15
n=len(rows)
for kind in D:
    L=sorted(((tot[k]/n,k[1]) for k in tot if k[0]==kind),reverse=True)
    print(kind,'turns a seat',round(sum(x for x,_ in L),1))
    print('\n'.join(f"  {x:.2f} {nd:22}{D[kind][nd]['boost']['trigger']}x{D[kind][nd]['boost'].get('count',1)}  t{S.mean(turn[kind,nd]):.0f} missed {100*miss[kind,nd]/n:.0f}% of seats, met within 15 turns after {100*late20[kind,nd]/miss[kind,nd]:.0f}%" for x,nd in L[:30]))
