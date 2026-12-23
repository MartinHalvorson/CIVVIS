import json,glob,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
enc=[]; pal=C(); zero=C(); minor=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    cit={}; who={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); cit={}; own={}
            def walk(o,pl=None,civ=None):
                if isinstance(o,dict):
                    pl=o.get('player',pl); civ=o.get('civ',civ)
                    if 'defense' in o and 'x' in o and 'y' in o: cit[o['x'],o['y']]=(o,pl,civ)
                    for v in o.values(): walk(v,pl,civ)
                elif isinstance(o,list):
                    for v in o: walk(v,pl,civ)
            walk(e)
        if '"defender_total_strength"' not in l or '"kind": "strike"' in l: continue
        e=json.loads(l); d=e.get('defender') or {}; p=e['preview']
        if d.get('type')!='district': continue
        q=[re.sub(r'\[.*?\]','',x).strip() for a in (p.get('defender_modifier_text') or {}).values() for x in a]
        c=cit.get((d['x'],d['y']))
        if not c: enc.append((f.split('/')[-2][11:],e['turn'],d['player'],d.get('hp'),d.get('wall_hp'),p['defender_strength'],p['defender_total_strength'],q))
        else:
            for x in q:
                if 'Palace' in x: pal[x,c[2],c[1],f.split('/')[-2][11:]]+=1
                if 'difficulty' in x: zero[x.split()[0],'minor' if (c[1] or 0)>=(6) else 'major',c[2],f.split('/')[-2][11:]]+=1
print(len(enc)); [print(x) for x in enc[:14]]
print(pal.most_common(20)); print(zero.most_common(30))
