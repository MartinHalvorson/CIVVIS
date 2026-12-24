import re,glob,os,collections,json
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); G=collections.defaultdict(set); ex={}
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' in l: k='state'
        else:
            try: k=json.loads(l).get('kind')
            except: k='UNPARSED'
        C[k]+=1; G[k].add(g); ex.setdefault(k,l[:260])
json.dump([(k,n,len(G[k]),ex[k]) for k,n in C.most_common()],open('evkinds.json','w'))
print('  '.join(f'{k}:{n}/{len(G[k])}' for k,n in C.most_common()))
for k in C:
    if k and re.search('err|fail|refus|throw|unknown|skip|drop|miss|stuck|timeout|abort',k): print(C[k],len(G[k]),ex[k])
