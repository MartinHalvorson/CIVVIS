import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
W={'WRITER':('APADANA','GREAT_LIBRARY','BOLSHOI_THEATRE','BROADWAY','OXFORD_UNIVERSITY'),'ARTIST':('APADANA','HERMITAGE'),'MUSICIAN':('APADANA','BOLSHOI_THEATRE','BROADWAY','SYDNEY_OPERA_HOUSE')}
C=collections.defaultdict(collections.Counter); games=collections.defaultdict(set)
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]; v=json.load(open(d+'/summary.json')).get('victory_target')
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; stuck=collections.Counter()
        for u in e['units']:
            k=u['kind'][11:]
            if k in W and u['kind'].startswith('UNIT_GREAT_') and not (u.get('great_person') or {}).get('can_activate'): stuck[k]+=1
        for k,n in stuck.items():
            c=C[k]; c['person-turns']+=n; best=None
            for x in e['cities']:
                for b in x.get('buildable') or []:
                    nm=b['t'][9:]
                    if nm in W[k]: best=min(best or (999,''),(b.get('p') or 999,nm))
            if best: c['wonder on menu']+=n; c[best[1]]+=n; c['within 10 turns']+=n*(best[0]<=10); games[k].add((run,v))
for k in C: print(k,dict(C[k]),len(games[k]),sorted(games[k])[:9])
