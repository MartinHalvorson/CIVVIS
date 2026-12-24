import json,glob,os,collections,statistics as st
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
off=collections.Counter(); games=collections.defaultdict(set); made=collections.Counter(); mg=collections.defaultdict(set); mt=collections.defaultdict(list); turns=collections.defaultdict(list)
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d); last=None; p=d+'/decisions.jsonl'
    if os.path.exists(p):
        for l in open(p,errors='replace'):
            if '"produce"' not in l and '"purchase' not in l: continue
            for o in json.loads(l)['orders']:
                if o['kind'] in('produce','purchase','purchase_faith'): made[o['verb'].split(';')[0]]+=1; mg[o['verb'].split(';')[0]].add(g)
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        for c in e['cities']:
            for b in c.get('buildable') or []:
                k=b['t']; off[k]+=1; games[k].add(g); mt[k].append(b.get('p') or 0); turns[k].append(t)
print('item | games offered | city-turns | games ordered | orders | median turns to build | median turn')
R=[(len(games[k]),n,len(mg[k]),made[k],st.median(mt[k]),st.median(turns[k]),k) for k,n in off.items() if len(games[k])>=8]
R.sort(key=lambda r:(r[2]/r[0],-r[1]))
for r in R[:110]: print('%-42s %2d %6d %2d %4d %5.0f t%d'%(r[6],*r[:6]))
