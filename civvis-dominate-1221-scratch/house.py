import json,collections,re
R=[r for r in json.load(open('grow.json')) if r['pop']>0]; C=collections.Counter
B=json.load(open('/Users/civvis/CIVVIS/data/buildings.json')); W=json.load(open('/Users/civvis/CIVVIS/data/wonders.json'))
print({k:v for k,v in list(B.items())[1][1].items()} if isinstance(B,dict) else type(B))
hb={k:v['housing'] for k,v in B.items() if isinstance(v,dict) and v.get('housing')}; hw={k:v.get('housing') for k,v in W.items() if isinstance(v,dict) and v.get('housing')}
print('ours',hb,hw)
key=lambda s:s.replace('BUILDING_','').lower()
c=C(); w=C(); ex={}
for r in R:
    p={key(x) for x in (r['pill'] or [])}
    o=sum(hb.get(key(b),0) for b in r['buildings'] if key(b) not in p)+sum(hw.get(key(x['type'] if isinstance(x,dict) else x),0) or 0 for x in r['wonders'])
    d=r['housing_from_buildings']-o; c[d]+=1
    if d: w[r['civ'][13:],d,tuple(sorted(key(b) for b in r['buildings'] if key(b) in hb or True))[:0]]+=1; ex.setdefault((r['civ'],d),(r['run'],r['turn'],r['name'],r['housing_from_buildings'],o,[key(b) for b in r['buildings']],r['wonders'],r['pill'],r['gov'],r['pol']))
print(c); print(w.most_common(14))
for k,v in list(ex.items())[:10]: print(k,v)
for f in ('housing_from_water','housing_from_districts','housing_from_improvements','housing_from_civics','housing_from_great_people','housing_from_starting_era','housing_from_great_works'): print(f,C(r[f] for r in R).most_common(9))
print('sum check',C(round(r['housing']-sum(r[k] for k in r if k.startswith('housing_from')),1) for r in R).most_common(6))
