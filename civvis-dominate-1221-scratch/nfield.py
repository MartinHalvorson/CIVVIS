import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; q=collections.Counter(); near=collections.Counter(); head=collections.Counter(); probe=collections.Counter()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    seen=-1
    for l in open(f,errors='replace'):
        if '"repair_probe"' in l:
            e=json.loads(l); probe[e['district'],e['has_district'],e['pillaged'],len(e['offered'])]+=1; continue
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==seen: continue
        seen=e['turn']
        for c in e['cities']:
            pil={d['type'] for d in c['districts'] if d['pillaged']}
            for b in c.get('buildable') or []:
                if b['t'] in pil: q['centre' if b['t']=='DISTRICT_CITY_CENTER' else 'other',b.get('n'),len(b.get('s') or [])]+=1
                if b['t']=='DISTRICT_CITY_CENTER' and b['t'] in pil: head[str(c.get('producing'))[:22]]+=1
print(q); print(probe.most_common(12)); print(head.most_common(14))
