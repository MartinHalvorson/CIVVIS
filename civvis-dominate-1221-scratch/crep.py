# host quotes for repairs of centre buildings and the City Center
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; q=collections.Counter()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    seen=-1
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==seen: continue
        seen=e['turn']
        for c in e['cities']:
            pil=set(c.get('pillaged_buildings') or [])
            cc=any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c['districts'])
            for b in c.get('buildable') or []:
                if b['t'] in pil and b['t'] in('BUILDING_MONUMENT','BUILDING_GRANARY','BUILDING_WATER_MILL','BUILDING_LIBRARY','BUILDING_MARKET'): q[b['t'],b['c'],b['pr'],b['p']]+=1
                if b['t']=='DISTRICT_CITY_CENTER': q[b['t'],b['c'],b['pr'],b['p'],cc]+=1
for k,v in sorted(q.items(),key=str)[:60]: print(k,v)
