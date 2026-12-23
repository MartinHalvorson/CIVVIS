from co2plant import *
import itertools
def groups(e,W):
    plants=[]
    for c in e['cities']:
        if 'BUILDING_COAL_POWER_PLANT' in c['buildings']:
            for d in c['districts']:
                if d['type'] in('DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HANSA','DISTRICT_OPPIDUM') and d['complete']: plants.append((d['x'],d['y'],c['name'],c.get('id')))
    dem=[(c,(c.get('power') or {}).get('temporary') or 0) for c in e['cities']]; dem=[(c,p) for c,p in dem if p>0]
    return plants,dem,{c['name']:[i for i,q in enumerate(plants) if dist(q[:2],(c['x'],c['y']),W)<=6] for c,_ in dem}
rows=[];orders=collections.defaultdict(lambda:[0,0])
for g,W,E in boards():
    by={e['turn']:e for e in E}
    for t in sorted(by):
        if t+1 not in by or t+2 not in by: continue
        a,b,c=by[t],by[t+1],by[t+2]
        if any((x.get('climate') or {}).get('co2_ours') is None for x in(a,b,c)): continue
        if any('FOSSIL' in y or y=='BUILDING_POWER_PLANT' for x in(a,b) for ci in x['cities'] for y in ci['buildings']): continue
        fu=lambda e:collections.Counter(M[u['kind']][0][9:] for u in e['units'] if u['kind'] in M for _ in range(M[u['kind']][1]))
        ua=fu(a)
        if ua!=fu(b) or ua['URANIUM']: continue
        va,vb=variants(a,W),variants(b,W)
        if not va['ok'] or not vb['ok'] or not va['tot'] or va['tot']!=vb['tot']: continue
        lumps=((c['climate']['co2_ours']-a['climate']['co2_ours'])/2-ua['COAL']*L['COAL']-ua['OIL']*L['OIL'])/L['COAL']
        P,D,reach=groups(a,W)
        if va['first plant']==va['empire']: 
            continue
        def pool(order):
            z=collections.Counter()
            for ct,p in D: z[min(reach[ct['name']],key=order)]+=p
            return sum(math.ceil(v/4-1e-9) for v in z.values())
        cnt=collections.Counter(i for v in reach.values() for i in v)
        # fewest plants that cover all cities: greedy by reach
        v={'empire':va['empire'],'first in list':pool(lambda i:i),'last in list':pool(lambda i:-i),'most cities in reach':pool(lambda i:(-cnt[i],i))}
        for k,x in v.items(): orders[k][0]+=1; orders[k][1]+=abs(lumps/2-x)<.33
        rows.append((g,t,'lumps a turn',round(lumps/2,2),v,'power',[p for _,p in D],'reach',list(reach.values()),'units',dict(ua),'coal',(a.get('strategic_resources') or {}).get('RESOURCE_COAL') if isinstance(a.get('strategic_resources'),dict) else ''))
print(len(rows),{k:tuple(v) for k,v in orders.items()})
for r in rows[::max(1,len(rows)//26)]: print(*r)
