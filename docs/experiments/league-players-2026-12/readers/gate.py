#!/usr/bin/env python3
"""Did the free routes reach the game? 12 maps of each table to t60 against base. Exit 0 only if both pass."""
import json,pathlib
R=pathlib.Path(__file__).parent; ok=True
def load(p):
    o={}
    for l in open(p):
        r=json.loads(l) if l.strip() else {}
        if r.get('kind')=='game':
            t=r.get('trace') or []; t=json.loads(t) if isinstance(t,str) else t
            o[r['seed']]={x['turn']:x for x in t}
    return o
for k in ('fresh','science'):
    a,b=load(R/'smoke'/f'{k}.jsonl'),load(R/'base'/f'{k}.jsonl'); s=[x for x in a if x in b and 60 in a[x] and 60 in b[x]]
    d={f:sum(a[x][60][f]-b[x][60][f] for x in s)/max(1,len(s)) for f in ('trade_capacity','trade_routes','cities','production','science','culture','gold','food')}
    good=len(s)>=10 and d['trade_capacity']>=2 and d['trade_routes']>=1.5; ok&=good
    print(k,len(s),'maps','PASS' if good else 'FAIL',{f:round(v,1) for f,v in d.items()})
raise SystemExit(0 if ok else 1)
