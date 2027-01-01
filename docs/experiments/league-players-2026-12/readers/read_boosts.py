"""read_boosts.py ROWS: for each technology and civic, how often its boost was missed, by how much, and how late."""
import json,sys,collections,statistics as S
from pathlib import Path; B=str(Path(__file__).resolve().parents[4])+'/'
def load(n):
    T=json.load(open(B+f'data/{n}.json')); 
    try: M=json.load(open(B+f'mods/better-balanced-game/{n}.json'))
    except FileNotFoundError: M={}
    return T
D={'tech':load('techs'),'civic':load('civics')}
rows=[r for l in open(sys.argv[1]) for r in [json.loads(l)] if r.get('kind')=='game']
who=sys.argv[2].split(',') if len(sys.argv)>2 else None
if who: rows=[r for r in rows if r['player_target'] in who]
print(len(rows),'seats')
for kind,spec in D.items():
    out=[];tot=0
    for node,v in spec.items():
        if not v.get('boost'): continue
        known=[r['project_turns'] for r in rows if f'{kind}:{node}' in r['project_turns']]
        if not known: continue
        miss=[p for p in known if f'short:{node}' in p]
        t=S.mean(p[f'{kind}:{node}'] for p in known)
        late=[p[f'late:{node}']-p[f'{kind}:{node}'] for p in miss if f'late:{node}' in p]
        short=collections.Counter(p[f'short:{node}'] for p in miss)
        save=.4*v['cost']/2*len(miss)/len(rows)   # Online costs half
        tot+=save
        b=v['boost']; trig=b['trigger']+(f"x{b['count']}" if b.get('count') else '')
        out.append((save,node,trig,round(100*len(known)/len(rows)),round(100*len(miss)/len(known)),round(t),round(v['cost']/2*.4),dict(short.most_common(3)),f"{len(late)}/{len(miss)} late, median +{S.median(late):.0f}" if late else ''))
    out.sort(reverse=True); print(f'== {kind}: missed a seat {tot:.0f}')
    for o in out: print(f"{o[0]:6.0f} {o[1]:24}{o[2]:34} known {o[3]:3}% missed {o[4]:3}% t{o[5]:<4} worth {o[6]:4} short {o[7]} {o[8]}")
