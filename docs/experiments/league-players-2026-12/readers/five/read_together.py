"""read_together.py ROWS: the look at exp_together; coins from coins.py. No win rate."""
import json,sys,collections,statistics as st
import read_groups as G, coins
R0=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game']
K=coins.coins(R0,['exp_together','exp_setups']); R=[r for r in R0 if (r['seed'],r['seat']) in K]
bad=sum((('exp_setups' in K[r['seed'],r['seat']])!=bool(r['project_turns'].get('exp_setups'))) for r in R)
print(len(R),'seats',len({r['seed'] for r in R}),'tables; exp_setups on the rows disagrees with coins.py in',bad)
G.NAMES=['TOGETHER','SETUPS']; G.bits=lambda s,p:('exp_together' in K[s,p])+2*('exp_setups' in K[s,p])
num=lambda r,k:((r['project_turns'].get(k) or 10000)-10000)/10
F=sorted({k.split(':')[2] for r in R for k in r['project_turns'] if ':ad:' in k})
def per(t,fs):
    def y(r):
        n=sum(num(r,f'am{t}:ad:{f}:n') for f in fs); return sum(num(r,f'am{t}:ad:{f}:now') for f in fs)/n if n else 0
    return y
tr=lambda f,t:(lambda r:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0))
Y=[(f'points a district t{t}',per(t,F)) for t in(60,80,100,125)]+[(f't100 {f}',per(100,[f])) for f in F]+[(f'districts t100',lambda r:sum(num(r,f'am100:ad:{f}:n') for f in F))]+[(f'{f} t{t}',tr(f,t)) for t in(60,80,100,125) for f in('production','science','culture')]
for n,y in Y:
    b,e,_=G.fit(R,y); print(f'{n:28s} mean {sum(map(y,R))/len(R):7.2f}  '+'  '.join(f'{m} {v:+.2f} (error {s:.2f}, z {v/s if s else 0:+.1f})' for m,v,s in zip(G.NAMES,b,e)))
