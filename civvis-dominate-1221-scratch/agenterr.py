import json,glob,os,collections,re
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); G=collections.defaultdict(set); ex={}
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]
    for l in open(d+'/events.jsonl',errors='replace'):
        if 'error' not in l[:6000] or '"favor_sources"' in l: continue
        try:e=json.loads(l)
        except: continue
        if 'error' in str(e.get('kind')) or e.get('error'):
            m=re.sub(r'\d+','#',str(e.get('message') or e.get('error')))[:200]; k=(e['kind'],m); C[k]+=1; G[k].add(g); ex.setdefault(k,{x:y for x,y in e.items() if x not in('run','ctx','utc')})
for k,n in C.most_common(40): print(n,len(G[k]),k,str(ex[k])[:300])
