import json,glob,os,collections,re
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); G=collections.defaultdict(set); D=collections.Counter(); ex={}
for d in sorted(glob.glob(S+'civvis-*')):
    p=d+'/decisions.jsonl'; g=os.path.basename(d)[7:]
    if not os.path.exists(p): continue
    seen=set()
    for l in open(p,errors='replace'):
        try:e=json.loads(l)
        except: continue
        dd=e.get('decision') or {}; t=dd.get('turn')
        if (t) in seen: continue
        seen.add(t); D['turns']+=1
        for u in dd.get('unmapped') or []:
            u=str(u); k=re.sub(r'\d+','#',u); C[k]+=1; G[k].add(g); ex.setdefault(k,(g,t,u))
print(D, len(C))
for k,n in C.most_common(150): print(n,len(G[k]),k[:150],'' if '#' not in k else ex[k])
