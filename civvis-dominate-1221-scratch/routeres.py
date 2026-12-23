# routeres.py: for logged routes between our own cities, the game's yields minus the plain domestic rule
import json,collections,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
F={'CAMPUS','HOLY_SITE','THEATER','ENTERTAINMENT_COMPLEX','WATER_ENTERTAINMENT_COMPLEX','GOVERNMENT','DIPLOMATIC_QUARTER','ACROPOLIS','LAVRA','SEOWON','STREET_CARNIVAL','WATER_STREET_CARNIVAL','OBSERVATORY','HIPPODROME','THANH'}
P={'ENCAMPMENT','INDUSTRIAL_ZONE','COMMERCIAL_HUB','HARBOR','GOVERNMENT','DIPLOMATIC_QUARTER','HANSA','ROYAL_NAVY_DOCKYARD','COTHON','SUGUBA','IKANDA','OPPIDUM'}
spec=lambda ds:[d for d in ds if d not in('CITY_CENTER','AQUEDUCT','NEIGHBORHOOD','WONDER','CANAL','DAM','SPACEPORT','MBANZA','BATH','AERODROME')]
for w in sys.argv[1:]:
    st=y.load_states(S+'logs/'+rank[w][1]); seen=set(); out=collections.Counter(); ex={}
    for t in sorted(st):
        s=st[t]; C={(c['x'],c['y']):c for c in s['cities']}
        for r in s.get('trade_routes') or []:
            o,d=C.get((r['origin_x'],r['origin_y'])),C.get((r['destination_x'],r['destination_y']))
            if not o: continue
            v={k:x for k,x in r['yields'].items() if x}
            if not d: key=('ABROAD',tuple(sorted(v.items())),tuple(s.get('policies') or [])[:0]); 
            else:
                ds=[q['type'][9:] for q in d['districts'] if q.get('complete')]
                f=1+sum(q in F for q in ds); p=1+sum(q in P for q in ds)
                k=dict(v); k['food']=k.get('food',0)-f; k['production']=k.get('production',0)-p
                key=('HOME',tuple(sorted((a,round(b,1)) for a,b in k.items() if b)),'spec %d'%len(spec(ds)))
            i=(r['origin'],r['destination'],key)
            if i in seen: continue
            seen.add(i); out[key]+=1; ex.setdefault(key,(t,o['name'],d and d['name'],r.get('posts_own'),r.get('posts_foreign'),[c for c in (s.get('policies') or []) if any(z in str(c) for z in('TRADE','CARAVAN','ECOM','TRIANG','COLLECTI','WISSEL','MARKET','ISOLA'))],s.get('government')))
    print('##',w)
    for k,n in out.most_common(9): print('  ',n,k,ex[k])
