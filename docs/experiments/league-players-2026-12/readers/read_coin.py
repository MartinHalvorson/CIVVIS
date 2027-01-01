#!/usr/bin/env python3
"""read_coin.py ROWS.jsonl ERR.txt: seats given the free thing by coin against the others in the same game."""
import collections,json,math,sys
M=(1<<64)-1
def coin(seed,pid):
    x=(seed*16+pid)&M; x=((x^(x>>30))*0xBF58476D1CE4E5B9)&M; x=((x^(x>>27))*0x94D049BB133111EB)&M; return (x^(x>>31))&1
games=collections.defaultdict(list)
for l in open(sys.argv[1]):
    r=json.loads(l)
    if r.get('kind')=='game':
        t=r.get('trace') or []; t=json.loads(t) if isinstance(t,str) else t
        games[r['seed']].append((coin(r['seed'],r['seat']),r['win'],{x['turn']:x for x in t},r['seat']))
bad=0; P=collections.defaultdict(lambda:[0,0,0,0])
for l in open(sys.argv[2]):
    if l.startswith('PZ|'):
        _,s,t,p,g,pl,ti,cap=l.strip().split('|'); s,t,p,g=map(int,(s,t,p,g))
        if s in games and any(x[3]==p for x in games[s]) : bad+=coin(s,p)!=g
        q=P[t,g]; q[0]+=1; q[1]+=int(pl); q[2]+=int(ti); q[3]+=int(cap)
print(len(games),'games; coin mismatches with the engine:',bad)
for t in (40,60,80,100):
    print(f'  t{t} given v not:','; '.join(f'{n} {P[t,1][i]/max(1,P[t,1][0]):.2f} v {P[t,0][i]/max(1,P[t,0][0]):.2f}' for i,n in ((1,'Plaza'),(2,'its building'),(3,'capacity'))))
def eff(f):
    xy=xx=0; per=[]; a=[];b=[]
    for g in games.values():
        q=[(x[0],float(v)) for x in g if (v:=f(x)) is not None]
        if len(q)<2: continue
        mx=sum(x for x,_ in q)/len(q); my=sum(y for _,y in q)/len(q); per.append([(x-mx,y-my) for x,y in q])
        for x,y in q: (a if x else b).append(y)
    xx=sum(x*x for g in per for x,_ in g); m=sum(x*y for g in per for x,y in g)/xx
    se=math.sqrt(sum(sum(x*(y-m*x) for x,y in g)**2 for g in per))/xx; return m,se,sum(a)/len(a),sum(b)/len(b)
m,se,a,b=eff(lambda x:x[1]); print(f'WINS {100*a:.1f}% v {100*b:.1f}%: {100*m:+.2f} of 100 (error {100*se:.2f}, z {m/se:+.2f})')
for t in (60,100,150):
    print(f'  t{t}','; '.join(f'{k} {e[3]:.1f}{e[0]:+.1f} (z {e[0]/e[1]:+.1f})' for k in ('cities','population','production','science','culture','trade_routes') if (e:=eff(lambda x:(x[2].get(t) or {}).get(k))) and e[1]))
