#!/usr/bin/env python3
"""price_boosts.py ROWS: for each trigger a seat could pay for, what is lacking when the node is learned, its Production price, and the Science or Culture the boost pays per Production."""
import json,sys,collections,statistics as S
from pathlib import Path; B=str(Path(__file__).resolve().parents[4])+'/data/'
D={k:json.load(open(B+f'data/{k}s.json'.replace('data/','',1))) for k in('tech','civic')}
U=json.load(open(B+'units.json')); BL=json.load(open(B+'buildings.json')); DI=json.load(open(B+'districts.json')); W=json.load(open(B+'wonders.json')) if __import__('os').path.exists(B+'wonders.json') else {}
rows=[r for l in open(sys.argv[1]) for r in [json.loads(l)] if r.get('kind')=='game' and r['player_target'] in('science','civvis','domination')]
def price(b,t):
    k,x=(b['trigger'].split(':')+[None])[:2] if ':' in b['trigger'] else (b['trigger'],b.get('target') or b.get('what') or b.get('unit') or b.get('building') or b.get('district') or b.get('improvement'))
    return k,x
out=[]
for kind,spec in D.items():
    for node,v in spec.items():
        b=v.get('boost')
        if not b: continue
        q=[(r['project_turns'][f'short:{node}'],r['project_turns'][f'{kind}:{node}']) for r in rows if f'short:{node}' in r['project_turns']]
        if len(q)<.1*len(rows): continue
        k,x=(b['trigger'].split(':')+[None])[:2]; need=S.mean(s for s,_ in q); t=S.mean(t for _,t in q); pc=(1+9*min(1,t/160))
        if k=='units_of' and x in U: c=U[x]['cost']/2; how='train'
        elif k=='building' and x in BL: c=BL[x]['cost']/2; how='build'
        elif k=='district' and x in DI: c=DI[x]['cost']/2*(1+9*(t/200)); how='district, price a guess'
        elif k in('improvement','improvement_on_resource'): c=(50+4*6)/2/3; how='a third of a Builder'
        else: c=None; how=f'{k} {x}'
        val=.4*v['cost']/2
        out.append((val/(need*c) if c and need else -1,kind,node,k,x,b.get('count',1),t,len(q)/len(rows),need,need*c if c else None,val,how))
for o in sorted(out,key=lambda o:-o[0]):
    r,kind,node,k,x,n,t,m,need,c,val,how=o
    print(f"{node:22}{k}:{x} x{n}  t{t:.0f} missed {100*m:.0f}%, {need:.1f} short, "+(f"{c:.0f} Production pays {val:.0f}: {r:.2f} each ({how})" if c else f"pays {val:.0f} ({how})"))
