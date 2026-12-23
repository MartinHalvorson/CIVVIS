import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; R='/Users/civvis/CIVVIS/data/'
U=json.load(open(R+'units.json')); B=json.load(open(R+'buildings.json'))
C=collections.Counter
rows=[]; seen_keys=None
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2]; best=0; bestr=0; hills={}; last=None
    for l in open(f,errors='replace'):
        if '"plots"' in l and '"kind": "tiles' in l:
            e=json.loads(l)
            for p in (e['plots'] if isinstance(e['plots'],list) else []): hills[p['x'],p['y']]=(p.get('t') or '','' if p.get('f') is None else p.get('f'))
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if seen_keys is None: seen_keys=1; print('unit keys',list(e['units'][0])[:60]); print('plots',list(hills.items())[:2]); print('districts',e['cities'][0]['districts'] if e['cities'] else None)
        for u in e['units']:
            k=(u.get('kind') or u.get('type') or '')[5:].lower(); s=U.get(k)
            if s and s.get('class','')=='military' or s and s.get('strength'): best=max(best,s.get('strength',0) or 0); bestr=max(bestr,s.get('ranged_strength',0) or 0)
        if e['turn']==last: continue
        last=e['turn']
        for c in e['cities']:
            if c.get('defense') is None: continue
            gar=[(u.get('kind') or u.get('type'))[5:].lower() for u in e['units'] if (u.get('x'),u.get('y'))==(c['x'],c['y'])]
            rows.append(dict(run=run,t=e['turn'],c=c['name'],d=c['defense'],r=c.get('ranged_strength'),dmg=c['damage'],wd=c['wall_damage'],mw=c['max_wall_damage'],b=c['buildings'],ds=c['districts'],best=best,bestr=bestr,gar=gar,pal=c['capital'],ter=hills.get((c['x'],c['y'])),pol=e['policies'],gov=e['government'],civ=e.get('civ') or e.get('civilization')))
json.dump(rows,open(S+'cstr.json','w')); print(len(rows)); print({k:(v if k not in('b',) else '') for k,v in rows[3000].items()})
