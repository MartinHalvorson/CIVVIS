import json,collections,statistics as st
from pathlib import Path; B=str(Path(__file__).resolve().parents[4])+'/'
T=json.load(open(B+'data/techs.json')); O=json.load(open(B+'mods/better-balanced-game/techs.json'))
for k,v in O.items():
    if k in T and isinstance(v,dict): T[k].update({a:b for a,b in v.items() if b is not None})
def closure(k,seen=None):
    seen=set() if seen is None else seen
    for p in T[k].get('requires') or []:
        if p not in seen: seen.add(p); closure(p,seen)
    return seen
road=closure('industrialization'); print('Industrialization needs',len(road),sorted(road)); print('cost of the road',sum(T[k]['cost'] for k in road)+T['industrialization']['cost'],'(standard)')
R=[r for r in map(json.loads,open('boosts/one.jsonl')) if r.get('kind')=='game' and r['seat']%2==1]
S=[r for r in R if r['player_target'] in('science','civvis')]
W=[r for r in S if r['win'] and r['victory']=='science']
for lab,G in (('all',S),('science winners',W)):
    off=collections.Counter(); n=[]; cost=[]; when=collections.defaultdict(list)
    for r in G:
        t={k[5:]:v for k,v in r['project_turns'].items() if k.startswith('tech:')}
        I=t.get('industrialization'); 
        if I is None: continue
        d=[k for k,v in t.items() if v<I and k not in road and k in T]
        n.append(len(d)); cost.append(sum(T[k]['cost'] for k in d))
        for k in d: off[k]+=1; when[k].append(t[k])
    print(lab,len(n),'off-road technologies before it: mean %.1f, cost %.0f against the road'%(st.mean(n),st.mean(cost)))
    print('  ',[(k,f'{c/len(n):.0%}',round(st.median(when[k])),T[k]['cost']) for k,c in off.most_common(26)])
    for k in ('apprenticeship','education','military_engineering','engineering','machinery','construction','mathematics','iron_working','currency','horseback_riding','castles','banking','astronomy','stirrups'):
        pass
# does an earlier Industrialization go with winning, inside the table?
import math
G=collections.defaultdict(list)
for r in S:
    I=r['project_turns'].get('tech:industrialization')
    if I: G[r['seed']].append((I,r['win']))
E=[(a,w) for g in G.values() for a,w in g]; E.sort()
q=len(E)//5
print('win rate by turn of Industrialization, fifths:',[(E[i*q][0],E[min(len(E),(i+1)*q)-1][0],round(100*sum(w for _,w in E[i*q:(i+1)*q])/q,1)) for i in range(5)])
