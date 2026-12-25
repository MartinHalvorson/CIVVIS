import json,glob,collections
H='/Users/civvis/civvis-civ6-runs/hotseat/'
C=collections.defaultdict(collections.Counter); seen=set(); ex=[]
for f in sorted(glob.glob(H+'single-2026122[45]T*/*-p[1-5]/events.jsonl')):
    prev=None; w0=None; n=0; made=collections.Counter()
    for l in open(f,errors='ignore'):
        if '"kind":"state"' not in l: continue
        try: e=json.loads(l,strict=False)
        except Exception: continue
        if e['turn']>30: break
        u=collections.Counter(x['kind'].replace('UNIT_','') for x in e.get('units') or []); cs=e.get('cities') or []
        if w0 is None:
            if e['turn']!=1 or cs: break
            w0=sum(v for k,v in u.items() if k not in('SETTLER','BUILDER')); key=(tuple((x['x'],x['y']) for x in e['units'][:2]))
            if key in seen: break
            seen.add(key)
        if prev:
            pc,pu,pt=prev; d=len(cs)-pc
            if d==1:
                # units a city was about to finish count as trained
                ds=u['SETTLER']-(pu['SETTLER']-1); db=u['BUILDER']-pu['BUILDER']
                fin=[q for q in pq if q in('UNIT_SETTLER','UNIT_BUILDER')]
                C[w0,len(cs)]['settler %+d builder %+d%s'%(ds,db,' (one was in training)' if fin else '')]+=1
        prev=(len(cs),u,e['turn']); pq=[c.get('producing') or (c.get('queue') or [None])[0] for c in cs]
print(len(seen),'different seats')
for k in sorted(C): print('seats with %d soldiers at the start, city %d:'%k,dict(C[k].most_common(8)))
