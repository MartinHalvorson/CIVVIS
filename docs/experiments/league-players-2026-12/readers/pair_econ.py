#!/usr/bin/env python3
"""pair_econ.py NEW.jsonl BASE.jsonl: the measured seat's economy map by map."""
import json,math,sys
def rows(p):
    o={}
    for l in open(p):
        r=json.loads(l)
        if r.get('kind')=='game':
            t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; o[r['seed'],r['seat']]={x['turn']:x for x in t}
    return o
def z(d): m=sum(d)/len(d); se=math.sqrt(sum((v-m)**2 for v in d)/(len(d)-1)/len(d)) if len(d)>1 else 0; return m,(m/se if se else 0)
a,b=rows(sys.argv[1]),rows(sys.argv[2])
for t in (40,60,80,100):
    s=[k for k in a if k in b and t in a[k] and t in b[k]]
    if len(s)<3: continue
    print(f't{t} {len(s)} maps:','; '.join('%s %.1f%+.1f (z %+.1f)'%((f,sum(b[k][t][f] for k in s)/len(s))+z([a[k][t][f]-b[k][t][f] for k in s])) for f in('cities','population','districts','production','science','culture','trade_capacity')))
