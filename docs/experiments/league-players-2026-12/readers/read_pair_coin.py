#!/usr/bin/env python3
"""read_pair_coin.py A.jsonl A.err B.jsonl: two ten-seat runs on the same seeds and the same coin; A against B among the gifted seats."""
import json,math,sys,collections
def rows(p):
    o={}
    for l in open(p):
        r=json.loads(l)
        if r.get('kind')=='game':
            t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; o[r['seed'],r['seat']]=(r['win'],{x['turn']:x for x in t})
    return o
coin={}
for l in open(sys.argv[2]):
    f=l.split('|')
    if f[0]=='PZ': coin[int(f[1]),int(f[3])]=f[4]=='1'
a,b=rows(sys.argv[1]),rows(sys.argv[3])
def z(by):  # clustered by game
    m=[sum(v)/len(v) for v in by.values()]; n=len(m); mu=sum(m)/n; se=math.sqrt(sum((x-mu)**2 for x in m)/(n-1)/n); return mu,se,(mu/se if se else 0)
for name,flag in (('gifted seats',True),('the others',False)):
    ks=[k for k in a if k in b and coin.get(k) is flag]; g=collections.defaultdict(list)
    for k in ks: g[k[0]].append(a[k][0]-b[k][0])
    m,se,v=z(g); print(f'{name}: {len(ks)} pairs, wins {100*sum(b[k][0] for k in ks)/len(ks):.1f}% to {100*sum(a[k][0] for k in ks)/len(ks):.1f}%, {100*m:+.2f} of 100 (error {100*se:.2f}, z {v:+.2f})')
    if not flag: continue
    for t in (60,80,100,150):
        out=[]
        for f in ('cities','population','production','science','culture','gold','trade_capacity','districts'):
            g=collections.defaultdict(list)
            for k in ks:
                if t in a[k][1] and t in b[k][1]: g[k[0]].append(a[k][1][t][f]-b[k][1][t][f])
            if len(g)<5: continue
            m,se,v=z(g); base=[b[k][1][t][f] for k in ks if t in b[k][1]]; out.append(f'{f} {sum(base)/len(base):.1f}{m:+.1f} (z {v:+.1f})')
        print(f'  t{t}','; '.join(out))
