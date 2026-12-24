import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
who=collections.Counter(); ch=collections.defaultdict(collections.Counter); src=collections.Counter(); ours=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; g=os.path.basename(d)[7:]; seen=False
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']
        if not seen:
            seen=True; k=[x for x in e if 'leader' in x or 'civ' in x]; ours[str({x:e[x] for x in k if isinstance(e[x],str)})]+=1
            for r in e['rivals']: who[r.get('leader')]+=1
        for r in e['rivals']:
            for u in r.get('units') or []:
                if u['kind']=='UNIT_MISSIONARY': ch[(r.get('leader'),bool(r.get('at_war')))][u['spread_charges']]+=1
        for x in (e.get('faith_sources') or '').split('\n'):
            if x and not x.endswith('Cities'): src[x.split(' from ')[-1]]+=1
print(who.most_common(60)); print({k:dict(v) for k,v in ch.items() if 'GANDHI' in str(k) or 'CHANDRA' in str(k)}); a=collections.Counter()
for k,v in ch.items():
    if 'GANDHI' not in str(k): a.update(v)
print('others',dict(a)); print(src.most_common(25)); print(ours.most_common(3))
