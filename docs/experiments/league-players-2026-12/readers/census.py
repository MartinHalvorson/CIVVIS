#!/usr/bin/env python3
"""census.py BASE.jsonl NEW.jsonl [NEW.err]: routes and economy to t80 on the same maps, and what refused the hub."""
import collections,json,math,sys
def load(p):
    o={}
    for l in open(p):
        r=json.loads(l)
        if r.get('kind')=='game':
            t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; o[r['seed'],r['seat']]={x['turn']:x for x in t}
    return o
B,A=load(sys.argv[1]),load(sys.argv[2]); s=[x for x in A if x in B]; print(sys.argv[2],len(s),'seats on the same maps')
for t in (40,60,80):
    q=[x for x in s if t in A[x] and t in B[x]]; out=[]
    for f in ('trade_capacity','trade_routes','cities','production','science','culture','food','gold'):
        d=[A[x][t][f]-B[x][t][f] for x in q]; m=sum(d)/len(d); se=math.sqrt(sum((v-m)**2 for v in d)/(len(d)-1)/len(d)); out.append(f'{f} {sum(B[x][t][f] for x in q)/len(q):.1f}{m:+.1f} (z {m/se if se else 0:+.1f})')
    print(f'  t{t}','; '.join(out))
if len(sys.argv)>3:
    for lo,hi in ((30,49),(50,69),(70,80)):
        c=collections.Counter(l.rstrip('\n').split('|',5)[5] for l in open(sys.argv[3]) if l.startswith('HUB|') and lo<=int(l.split('|')[1])<=hi); n=sum(c.values()) or 1
        print(f'  t{lo}-{hi} of {n} city-turns:','; '.join(f'{w} {100*v/n:.0f}%' for w,v in c.most_common(11)))
