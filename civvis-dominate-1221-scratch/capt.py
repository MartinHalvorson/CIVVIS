import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
B=json.load(open('/Users/civvis/CIVVIS/data/buildings.json')); center={'BUILDING_'+k.upper() for k,v in B.items() if v.get('district')=='city_center'}|{'BUILDING_CASTLE','BUILDING_STAR_FORT','BUILDING_TSIKHE'}
shown=0; n=0; res=C(); ex=[]; off=C(); 
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; prev=None; pset=set()
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if prev and e['turn']==prev: continue
        ids={c['id']:c for c in e['cities']}
        if not shown and e['turn']>30:
            c=e['cities'][0]; print(json.dumps(c.get('buildable'))[:300]); print([k for k in c if 'orig' in k or 'capt' in k or 'found' in k or 'build' in k]); shown=1
        for i,c in ids.items():
            menu=set()
            for b in (c.get('buildable') or []): menu.add(b if isinstance(b,str) else b.get('type') or b.get('id') or b.get('item') or b.get('name') or b.get('t') or str(b))
            pil=set(c.get('pillaged_buildings') or [])
            ruined=any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c['districts'])
            for b in pil: off[('ruined' if ruined else 'ok'),('center' if b in center else 'other'),b in menu]+=1
            if prev and i not in pset and c['pop']>1:
                n+=1; bc=[b for b in c['buildings'] if b in center]; p=[b for b in bc if b in pil]
                res[('has center buildings' if bc else 'no center buildings'),len(p)]+=1; ex.append((run,e['turn'],c['name'],c['pop'],c['damage'],bc,p,[b for b in pil if b not in center]))
        prev=e['turn']; pset=set(ids)|pset
print('gained cities pop>1',n,res); print(off); [print(x) for x in ex[:25]]
