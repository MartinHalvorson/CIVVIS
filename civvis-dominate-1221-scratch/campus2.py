import json,glob,collections,re
rows=[]
for d in sorted(glob.glob('logs/*')):
    S={}; lane=None
    try: f=open(d+'/events.jsonl',errors='replace')
    except OSError: continue
    for l in f:
        if '"favor_sources"' in l:
            e=json.loads(l); S[e['turn']]=e
    if not S or max(S)<100: continue
    try: lane=json.load(open(d+'/summary.json')).get('victory_target')
    except Exception: pass
    camp={}; first={}; W=None
    for t in sorted(S):
        e=S[t]
        if W is None and 'TECH_WRITING' in (e.get('techs') or []): W=t
        n=0
        for c in e['cities']:
            ds=[q['type'][9:] for q in c.get('districts') or [] if q.get('complete') and q['type']!='DISTRICT_CITY_CENTER']
            n+=any(x in('CAMPUS','SEOWON','OBSERVATORY') for x in ds)
            fd=[x for x in ds if x not in('BATH','AQUEDUCT','NEIGHBORHOOD','CANAL','DAM','SPACEPORT')]
            if fd and c['name'] not in first: first[c['name']]=(t,fd[0])
        for k in (1,2,3,4):
            if n>=k: camp.setdefault(k,t)
    e=S.get(100) or S[max(S)]
    rows.append((lane,W,camp.get(1),camp.get(2),camp.get(3),camp.get(4),len((S.get(70) or e)['cities']),round((S.get(70) or e).get('science') or 0),round(e.get('science') or 0),[v[1][:10] for k,v in sorted(first.items(),key=lambda x:x[1])][:5],d[-16:]))
by=collections.defaultdict(list)
for r in rows: by[r[0]].append(r)
med=lambda x:sorted(x)[len(x)//2] if x else None
for l,rs in sorted(by.items(),key=lambda x:str(x[0])):
    print('##',l,'games',len(rs),'median Writing',med([r[1] for r in rs if r[1]]),'campus 1..4',[med([r[k] for r in rs if r[k]]) for k in(2,3,4,5)],'sci t70',med([r[7] for r in rs]),'sci t100',med([r[8] for r in rs]))
    c=collections.Counter(x for r in rs for x in r[9][1:4]); print('   districts 2-4:',c.most_common(8))
for r in by.get('science',[]): print(r)
