import json,glob,collections
R=collections.Counter(); refs=collections.Counter(); games=set(); ex=[]; ends=collections.Counter(); sites=collections.Counter()
for f in sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')):
    un={}; g=f.split('/')[-2][-9:]; turn=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); turn=e['turn']; un={}
            for c in e['cities']:
                fin={(w.get('x'),w.get('y')) for w in c.get('wonders') or []}
                for d in c['districts']:
                    if d['type']=='DISTRICT_WONDER' and (d.get('x'),d.get('y')) not in fin: un[(d['x'],d['y'])]=c['name']
            for u in e.get('units') or []:
                if (u.get('x'),u.get('y')) in un and 'BUILDER' in str(u.get('type') or u.get('kind')): ends['builder ended a turn there']+=1; games.add(g)
            continue
        if not un or not ('refused' in l or '"improve' in l or 'no_plot' in l): continue
        try: e=json.loads(l)
        except Exception: continue
        if (e.get('x'),e.get('y')) in un:
            k=(e.get('kind'),e.get('unit_kind'),str(e.get('improvement') or e.get('district') or e.get('building') or e.get('op') or e.get('why') or e.get('reason'))[:60])
            refs[k]+=1
            if len(ex)<3 and e.get('kind') in('order_refused','improve_refused'): ex.append((g,turn,un[(e['x'],e['y'])],{k:v for k,v in e.items() if k not in('run','utc','t','ctx')}))
print(dict(ends),'games',len(games))
for k,n in refs.most_common(15): print(n,k)
for x in ex: print(x)
