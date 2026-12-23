import json,sys,collections,concurrent.futures as cf
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
ST={w:y.load_states(S+'logs/'+rank[w][1]) for w in rank}
RATE=dict(coal=3,oil=3,uranium=3,horses=2,iron=2,niter=2,aluminum=2)
def one(a):
    w,t=a
    try: d=y.dump_mirror(sys.argv[1],S+'logs/'+rank[w][1],t)
    except Exception: return w,t,None,None
    return w,t,d['strategic_income_host_minus_model'],[p for p in d['plots'] if p.get('r') in RATE and p['own']]
jobs=[]
for w in ST:
    ts=[t for t in sorted(ST[w]) if t>=40]; jobs+=[(w,t) for t in ts[::max(1,len(ts)//int(sys.argv[2]))]]
C=collections.Counter(); ex=[]
with cf.ThreadPoolExecutor(5) as pool:
    for w,t,dd,P in pool.map(one,jobs):
        if not dd: continue
        D={(q['x'],q['y']):q for c in ST[w][t]['cities'] for q in c.get('districts') or []}
        pol=ST[w][t].get('policies') or []
        for k,r in RATE.items():
            v=dd.get(k,0); eng=2 if w=='VICTORIA_ALT' and k in('iron','coal') else 0; r+=eng
            here=[p for p in P if p['r']==k]
            # plots whose resource we do not connect: under a placed district or wonder
            dist=sum(1 for p in here if (p['x'],p['y']) in D and not p['p'] and D[(p['x'],p['y'])]['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER'))
            won=sum(1 for p in here if p['wo'] or D.get((p['x'],p['y']),{}).get('type')=='DISTRICT_WONDER')
            if v or dist or won: C[('missing',round(v/r,2),'district',dist,'wonder',won)]+=1
            if abs(v-r*dist)>.01: ex.append((w,t,k,'host-ours',v,'d',dist,'w',won,[(p['x'],p['y'],p['im'],p['d'],p['df'],p['wo'],p['p']) for p in here]))
for k,v in C.most_common(): print(v,*k)
for e in ex: print(*e)
