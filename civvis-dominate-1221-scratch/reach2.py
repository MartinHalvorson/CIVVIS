import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/'
R=json.load(open(S+'reach.json')); need=collections.defaultdict(list)
for r in R:
    if r[6]>=6: need[r[0]].append(r)
T=collections.defaultdict(collections.Counter); names=collections.Counter()
for g,rs in need.items():
    f=[x for x in glob.glob(S+'logs/*/events.jsonl') if x.split('/')[-2].endswith(g)][0]; suz={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e['turn'] in suz: continue
            hit=None
            for k in ('city_states','minors','citystates'):
                for m in e.get(k) or []:
                    s=json.dumps(m)
                    if 'MEXICO' in s.upper(): hit=(m.get('suzerain'),)
            suz[e['turn']]=hit
            keys=[k for k in e if 'minor' in k or 'state' in k or 'suz' in k]
    for r in rs: T[str(suz.get(r[1]))][(min(r[6],10),'fuel' if r[3]>0 else 'dark')]+=1; 
    print(g,len(rs),keys,collections.Counter(str(v) for v in suz.values()).most_common(3))
for k,v in T.items(): print('Mexico City suzerain =',k,dict(sorted(v.items())))
