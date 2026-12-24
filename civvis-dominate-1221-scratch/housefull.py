# housefull.py: cities at their Housing limit from t80 on: what could still raise it, and was it on the menu?
import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'; C=collections.Counter(); n=0; full=0; pops=collections.Counter(); src=collections.defaultdict(float); un=collections.Counter(); uh=0
for d in sorted(glob.glob(S+'*')):
    try: f=open(d+'/events.jsonl')
    except Exception: continue
    last=None
    for l in f:
        if '"favor_sources"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')!='state' or e.get('ctx')!='agent' or e.get('frame') or e['turn']<80 or e['turn']%5: continue
        for c in e.get('cities') or []:
            n+=1; b={x['t'] for x in c.get('buildable') or []}
            if (c.get('amenities') or 0)<(c.get('amenities_needed') or 0):
                uh+=1; un['short by %d'%min(4,c['amenities_needed']-c['amenities'])]+=1
                for k in('BUILDING_ARENA','BUILDING_ZOO','DISTRICT_ENTERTAINMENT_COMPLEX','DISTRICT_WATER_ENTERTAINMENT_COMPLEX','BUILDING_TLACHTLI'):
                    if k in b: un['menu '+k]+=1
            if (c.get('housing') or 0)<=(c.get('pop') or 0):
                full+=1; pops[c['pop']//3*3]+=1
                for k in('BUILDING_GRANARY','DISTRICT_AQUEDUCT','DISTRICT_BATH','DISTRICT_NEIGHBORHOOD','DISTRICT_MBANZA','BUILDING_SEWER','BUILDING_LIGHTHOUSE','BUILDING_BARRACKS','BUILDING_UNIVERSITY','DISTRICT_PRESERVE'):
                    if k in b: C[k]+=1
                C['food surplus > 2']+=(c.get('food_surplus') or 0)>2
                for k in c:
                    if k.startswith('housing_from'): src[k]+=c[k] or 0
print('city readings',n,'at the limit',full,'unhappy',uh); print('on the menu of a full city:',{k:round(100*v/full) for k,v in C.most_common()},'%'); print('population of full cities',sorted(pops.items()))
print('mean housing by source',{k:round(v/full,2) for k,v in src.items()}); print('unhappy',{k:round(100*v/uh) for k,v in un.most_common()},'%')
