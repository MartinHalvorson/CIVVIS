# pillaged City Center buildings outside ruined cities: how common, how long, was the repair offered
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
B=json.load(open('/Users/civvis/CIVVIS/data/buildings.json')); center={'BUILDING_'+k.upper() for k,v in B.items() if v.get('district')=='city_center'}|{'BUILDING_CASTLE','BUILDING_STAR_FORT'}
turns=C(); games=C(); offered=C(); spells=[]; kinds=C(); ex=[]; ct=0
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; op={}; seen=-1
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==seen: continue
        seen=e['turn']
        for c in e['cities']:
            ct+=1
            ruined=any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c['districts'])
            pil=[b for b in (c.get('pillaged_buildings') or []) if b in center]
            k='ruined' if ruined else 'standing'
            menu={(b.get('type') or b.get('name')) if isinstance(b,dict) else b for b in (c.get('buildable') or [])}
            for b in pil:
                turns[k]+=1; offered[k,b in menu]+=1; kinds[k,b]+=1; games[k,run]+=1
                if not ruined: op.setdefault((c['id'],b),[e['turn'],0,c['name']]); op[(c['id'],b)][1]+=1
    for (cid,b),(t,n,name) in op.items(): spells.append(n); ex.append((n,run,name,b,t))
print('city-turns',ct,'pillaged centre building-turns',dict(turns)); print('games',C(k for k,_ in games)); print('offered',dict(offered)); print(kinds.most_common(20)); spells.sort(); print('spells',len(spells),'median',spells[len(spells)//2] if spells else None,'20+',sum(s>=20 for s in spells)); [print(x) for x in sorted(ex,reverse=True)[:12]]
