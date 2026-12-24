import json,collections,re
S='/Users/civvis/civvis-dominate-1221-scratch/'; R=json.load(open(S+'abreplay-last.json')); C=collections.Counter(); W=collections.Counter(); G=collections.defaultdict(lambda:[0,0])
lead={(r,t):l for r,t,l in json.load(open(S+'unique-jobs.json'))}
for r,t,a,b,_ in R:
    if a=='failed': continue
    l=lead[(r,t)]; G[l][0]+=1; G[l][1]+=bool(a or b)
    for side,L in(('old',a),('new',b)):
        for o in map(json.loads,L):
            v=str(o['verb'])
            if v.startswith('IMPROVE'): C[(side,v[20:])]+=1; W[(l,side,v[20:])]+=1
            else: C[(side,o['kind']+':'+v.split(':')[0][:24])]+=1
for s in('old','new'): print(s,[(k[1],n) for k,n in C.most_common() if k[0]==s][:18])
print({k:tuple(v) for k,v in G.items()}); print([k+(n,) for k,n in W.most_common(30)])
