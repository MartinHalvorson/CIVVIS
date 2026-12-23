import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; seq=collections.defaultdict(list); shown=0; first=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; last=None; hits=collections.defaultdict(list)
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l:
            e=json.loads(l); d=e.get('defender') or {}
            if d.get('type')=='district' and d.get('player')==0: hits[d.get('x'),d.get('y')].append((e['turn'],d.get('hp'),e.get('defender_hp_end')))
            continue
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==last: continue
        last=e['turn']
        for c in e['cities']:
            if c['damage']>=200:
                k=(run,c['name']); 
                if not seq[k]: first.append((run,c['name'],e['turn'],c['max_damage'],c['wall_damage'],c['max_wall_damage'],c['defense'],c['ranged_strength'],c['original_owner'],c['pop'],c.get('producing'),c['districts'][0] if c['districts'] else None,[d for d in c['districts'] if d['type']=='DISTRICT_CITY_CENTER'],hits[c['x'],c['y']][-3:]))
                seq[k].append(e['turn'])
print(len(seq)); 
for x in first[:12]: print(x)
print([(k,len(v),v[0],v[-1]) for k,v in seq.items()][:60])
