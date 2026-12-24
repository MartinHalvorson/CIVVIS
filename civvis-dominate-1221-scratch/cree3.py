import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
d=glob.glob(S+'*20261222T115503*')[0]; last=None; shown=False; own={}; H=[]
kinds=collections.Counter()
for l in open(d+'/events.jsonl',errors='replace'):
    if '"plots"' in l or '"tiles"' in l or '"owner_city"' in l or '"owned"' in l:
        e=json.loads(l); kinds[(e.get('kind'),e.get('ctx'),tuple(k for k in e if k in('plots','tiles','owned')))]+=1
        if not shown and e.get('kind')!='seat':
            for k in('plots','tiles','owned'):
                if e.get(k): print(e.get('kind'),e.get('turn'),k,str(e[k])[:700]); shown=True
    if '"favor_sources"' in l and not H:
        e=json.loads(l); H.append(1); print(list(e)[:200]); 
        for c in e['cities'][:1]: print(list(c))
print(kinds)
