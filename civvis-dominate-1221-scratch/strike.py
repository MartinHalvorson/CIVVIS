# what one nuclear strike does to a city of ours: the state before and after the turn it is ruined
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; n=0; share=C(); pops=[]; bl=C(); dl=C(); ex=[]; war=C(); dist=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; prev=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if prev and e['turn']==prev['turn']: continue
        if prev:
            pc={c['id']:c for c in prev['cities']}
            for c in e['cities']:
                p=pc.get(c['id'])
                cc=lambda c:any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c['districts'])
                if not p or cc(p) or not cc(c): continue
                n+=1; pops.append((p['pop'],c['pop'])); share[c['damage']]+=1
                a=set(c['buildings'])&set(p['buildings']); pil=set(c['pillaged_buildings'] or []); bl['all' if a<=pil else 'some' if a&pil else 'none']+=1
                others=[d for d in c['districts'] if d['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER') and d['complete']]
                for d in others: 
                    r=max(abs(d['x']-c['x']),abs(d['y']-c['y'])); dist[r,d['pillaged']]+=1
                lost=len(prev['units'])-len(e['units']); ex.append((run,e['turn'],c['name'],p['pop'],c['pop'],p['damage'],c['damage'],p['wall_damage'],c['wall_damage'],c['max_wall_damage'],'units',len(prev['units']),len(e['units'])))
        prev=e
print(n,share); print('pop',collections.Counter(b-a for a,b in pops)); print('ratio',sorted(round(b/a,2) for a,b in pops)); print('buildings pillaged',bl); print('districts by distance, pillaged?',sorted(dist.items())); [print(x) for x in ex[:14]]
