#!/usr/bin/env python3
"""read_switches.py FILE [turns]: each screened switch, on against off inside each table, errors by table."""
import json,math,sys,collections
L=[json.loads(l) for l in open(sys.argv[1])]; h=L[0]; idx={t:i for i,t in enumerate(h['genes'])}
G=collections.defaultdict(list)
for r in L:
    if r.get('kind')=='game':
        t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; G[r['seed']].append((r['genome'],r['win'],{x['turn']:x for x in t},r.get('techs_boosted',0)+r.get('civics_inspired',0)))
print(len(G),'games')
def z(v):
    n=len(v); mu=sum(v)/n; se=math.sqrt(sum((x-mu)**2 for x in v)/(n-1)/n) or 1e-9; return mu,se,mu/se
for s in h['screened']:
    i=idx[s]; out=[]
    d=[]
    for g in G.values():
        a=[100*x[1] for x in g if x[0][i]=='1']; b=[100*x[1] for x in g if x[0][i]=='0']
        if a and b: d.append(sum(a)/len(a)-sum(b)/len(b))
    mu,se,q=z(d); print(f'== {s}: wins {mu:+.1f} of 100 (error {se:.1f}, z {q:+.1f})')
    d=[]
    for g in G.values():
        a=[x[3] for x in g if x[0][i]=='1']; b=[x[3] for x in g if x[0][i]=='0']
        if a and b: d.append(sum(a)/len(a)-sum(b)/len(b))
    mu,se,q=z(d); print(f'   Eurekas and Inspirations {mu:+.2f} a seat (error {se:.2f}, z {q:+.1f})')
    for t in (40,60,100,150):
        o=[]
        for f in ('cities','population','production','science'):
            d=[]
            for g in G.values():
                a=[x[2][t][f] for x in g if x[0][i]=='1' and t in x[2]]; b=[x[2][t][f] for x in g if x[0][i]=='0' and t in x[2]]
                if a and b: d.append(sum(a)/len(a)-sum(b)/len(b))
            if len(d)>4: mu,se,q=z(d); o.append(f'{f} {mu:+.1f}({q:+.1f})')
        print(f'   t{t}','; '.join(o))
