import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
seen=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; last=None; prev=None; civ=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']
        if civ is None:
            civ=e.get('civ') or e.get('civilization') or e.get('leader'); seen[str(civ)]+=1
            for r in e['rivals']:
                if 'CREE' in str(r.get('civ'))+str(r.get('leader')): print('rival Cree',g)
        if 'CREE' in str(civ)+str(e.get('leader')):
            tr=[u for u in e['units'] if u.get('kind')=='UNIT_TRADER']; cap={k:v for k,v in e.items() if 'route' in k and not isinstance(v,(list,dict))}
            tiles=sum(len(c.get('plots') or c.get('tiles') or []) for c in e['cities']); row=(len(e['cities']),len(tr),str(cap),len(e.get('routes') or []),tiles,'POTTERY' in json.dumps(e.get('techs') or ''))
            if row!=prev: print(g[4:19],e['turn'],row); prev=row
print(seen.most_common(60))
