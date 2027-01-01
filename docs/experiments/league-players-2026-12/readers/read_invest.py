#!/usr/bin/env python3
"""read_invest.py BASE ARM...: ten-seat runs on the same seeds and coin; each arm against BASE and against the seats without a gift."""
import json,math,sys,collections
def rows(m):
    o={};coin={}
    for l in open(m+'.jsonl'):
        r=json.loads(l)
        if r.get('kind')=='game':
            t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; o[r['seed'],r['seat']]=(r['win'],{x['turn']:x for x in t})
    for l in open(m+'.err'):
        f=l.split('|')
        if f[0]=='PZ': coin[int(f[1]),int(f[3])]=f[4]=='1'
    return o,coin
def z(by):
    m=[sum(v)/len(v) for v in by.values()]; n=len(m); mu=sum(m)/n; se=math.sqrt(sum((x-mu)**2 for x in m)/(n-1)/n) or 1e-9; return mu,se,mu/se
F=('production','population','cities','food','science','culture','gold','districts')
base,coin=rows(sys.argv[1])
for m in sys.argv[1:]:
    o,c=rows(m); seeds=len({k[0] for k in o})
    w=[o[k][0] for k in o if c.get(k)]; v=[o[k][0] for k in o if c.get(k) is False]
    print(f'== {m}: {seeds} games, wins gifted {100*sum(w)/len(w):.1f}% others {100*sum(v)/len(v):.1f}%')
    for t in (30,40,60,80,100,150):
        inside=[];pair=[]
        for f in F:
            g=collections.defaultdict(lambda:([],[]))
            for k in o:
                if t in o[k][1] and k in c: g[k[0]][0 if c[k] else 1].append(o[k][1][t][f])
            d={s:[sum(a)/len(a)-sum(b)/len(b)] for s,(a,b) in g.items() if a and b}
            if len(d)>4:
                mu,se,zz=z(d); lv=[x for a,b in g.values() for x in b]; inside.append(f'{f} {sum(lv)/len(lv):.1f}{mu:+.1f}({zz:+.1f})')
            if m!=sys.argv[1]:
                g=collections.defaultdict(list)
                for k in o:
                    if c.get(k) and k in base and t in o[k][1] and t in base[k][1]: g[k[0]].append(o[k][1][t][f]-base[k][1][t][f])
                if len(g)>4: mu,se,zz=z(g); pair.append(f'{f} {mu:+.1f}({zz:+.1f})')
        print(f'  t{t} v no gift:','; '.join(inside))
        if pair: print(f'  t{t} v {sys.argv[1]}:','; '.join(pair))
