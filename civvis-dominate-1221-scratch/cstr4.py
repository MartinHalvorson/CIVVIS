# the game's total defense in a fight with a city, against the strength it reported for that city in the state just before
import json,glob,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
D=C(); parts=collections.defaultdict(C); resid=C(); n=0; dm=collections.defaultdict(C); ex=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    cit={}; seen=set()
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); cit={}
            def walk(o):
                if isinstance(o,dict):
                    if 'defense' in o and 'x' in o and 'y' in o: cit[o['x'],o['y']]=o
                    for v in o.values(): walk(v)
                elif isinstance(o,list):
                    for v in o: walk(v)
            walk(e); seen=set(); continue
        if '"defender_total_strength"' not in l or '"kind": "strike"' in l: continue
        e=json.loads(l); d=e.get('defender') or {}
        if d.get('type')!='district': continue
        c=cit.get((d['x'],d['y'])); p=e['preview']; k=(d['x'],d['y'])
        if not c: resid['no city']+=1; continue
        first=k not in seen; seen.add(k)
        t=p.get('defender_modifier_text') or {}
        q=[re.sub(r'\[.*?\]','',x).strip() for a in t.values() for x in a]
        g=collections.defaultdict(float)
        for x in q:
            m=re.match(r'([+-]\d+)\s+(.*)',x)
            if not m: continue
            v,w=int(m.group(1)),m.group(2)
            key='terrain' if 'Terrain' in w else 'health' if 'Damaged' in w else 'difficulty' if 'difficulty' in w else 'river' if 'River' in w else 'districts' if 'Districts' in w else 'walls' if 'Wall' in w else 'palace' if 'Palace' in w else 'garrison' if 'Garrison' in w else 'other'
            g[key]+=v
        gap=p['defender_total_strength']-c['defense']; D[round(gap)]+=1; n+=1
        if first:
            r=gap-g['terrain']-g['difficulty']-g['river']-g['other']; resid[round(r)]+=1
            dm['health '+str(int(g['health']))][round(r)]+=1
            if len(ex)<3 or (abs(r)>1 and len(ex)<9): ex.append((round(gap,1),round(r,1),c['defense'],p['defender_strength'],p['defender_total_strength'],c.get('damage'),d.get('hp'),q))
print(n,'total minus reported',D.most_common(20)); print('left after terrain, difficulty, river, other',resid.most_common(14))
for k,v in sorted(dm.items()): print('  ',k,v.most_common(6))
for x in ex: print(x)
