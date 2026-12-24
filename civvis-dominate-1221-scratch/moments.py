import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); G=collections.defaultdict(set); n=0; ex=None
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; e=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' in l: e=l
    if not e: continue
    e=json.loads(e); h=e.get('historic_moments')
    if ex is None: ex=1; print(e['turn'],json.dumps(h)[:1500]); print({k:v for k,v in e.items() if 'era' in k or 'dedic' in k})
    if isinstance(h,dict):
        n+=1
        for k,v in h.items(): C[k]+=v if isinstance(v,int) else 1; G[k].add(g)
print(n,'games'); 
for k,c in C.most_common(120): print(len(G[k]),c,k)
