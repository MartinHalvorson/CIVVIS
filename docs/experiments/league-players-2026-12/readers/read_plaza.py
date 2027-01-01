#!/usr/bin/env python3
"""read_plaza.py FOLDER: FOLDER/fresh.jsonl (Deity) and science.jsonl (King) against base, map by map."""
import collections,json,math,pathlib,sys
R=pathlib.Path(__file__).parent; A=pathlib.Path(sys.argv[1])
def rows(p):
    o={}
    for l in open(p):
        r=json.loads(l)
        if r.get('kind')=='game':
            t=r['trace']; t=json.loads(t) if isinstance(t,str) else t; o[r['seed']]=(r['win'],{x['turn']:x for x in t},r)
    return o
def timing(p):
    P=collections.defaultdict(lambda:[0,0,0])
    if p.exists():
        for l in open(p):
            if l.startswith('PZ|'):
                _,s,t,pid,g,pl,ti,c=l.strip().split('|')
                if g=='1': q=P[int(t)]; q[0]+=1; q[1]+=int(pl); q[2]+=int(ti)
    return '; '.join(f't{t} {q[1]/q[0]:.2f}/{q[2]/q[0]:.2f}' for t,q in sorted(P.items()) if t in(40,60,80,100))
def z(d): m=sum(d)/len(d); se=math.sqrt(sum((v-m)**2 for v in d)/(len(d)-1)/len(d)); return m,se,(m/se if se else 0)
tot=[]
for k,n in (('fresh','deity'),('science','king')):
    a,b=rows(A/f'{k}.jsonl'),rows(R/'base'/f'{k}.jsonl'); s=[x for x in b if x in a]
    print(n,len(s),'of',len(b),'maps | Plaza/its building: base',timing(A/f'timing-{n}.err'),'| gifted',timing(A/f'{k}.err'))
    d=[a[x][0]-b[x][0] for x in s]; tot+=d; m,se,v=z(d); print(f'  wins {sum(b[x][0] for x in s)} to {sum(a[x][0] for x in s)}: {100*m:+.1f} of 100 (error {100*se:.1f}, z {v:+.2f})')
    for t in (60,100):
        q=[x for x in s if t in a[x][1] and t in b[x][1]]
        print(f'  t{t}','; '.join('%s %.1f%+.1f (z %+.1f)'%(f,sum(b[x][1][t][f] for x in q)/len(q),*[z([a[x][1][t][f]-b[x][1][t][f] for x in q])[i] for i in (0,2)]) for f in('cities','population','production','science','culture','amenity_balance')))
    al=[(a[x][1].get(100,{}).get('alive',False))-(b[x][1].get(100,{}).get('alive',False)) for x in s]; m2,se2,v2=z(al); print(f'  alive at t100 {100*m2:+.1f} of 100 (z {v2:+.2f})')
m,se,v=z(tot); print(f'POOLED {len(tot)} maps: {100*m:+.1f} of 100 (error {100*se:.1f}, z {v:+.2f}); mark z 2.5')
