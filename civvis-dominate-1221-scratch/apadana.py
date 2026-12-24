import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
own=0; ex=[]; C=collections.Counter(); ap=collections.defaultdict(list); cost=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        for c in e['cities']:
            if 'BUILDING_APADANA' in (c.get('wonders') or []) or 'BUILDING_APADANA' in c['buildings'] or any('APADANA' in json.dumps(w) for w in c.get('wonders') or []):
                g=c.get('great_works'); a=[x for x in (g if isinstance(g,list) else []) if 'APADANA' in json.dumps(x)]
                ap[run].append((t,a if a else g if not isinstance(g,list) else len(g)))
            for b in c.get('buildable') or []:
                if b['t']=='BUILDING_APADANA': cost[b['c']]+=1
        for u in e['units']:
            g=u.get('great_person') or {}
            if len(ex)<2 and g.get('activation_plots') and u['kind'] in('UNIT_GREAT_WRITER','UNIT_GREAT_MUSICIAN'): ex.append((run,t,u['kind'],str(g)[:500]))
print(len(ap),'games owned Apadana'); 
for r,v in ap.items(): print(r,v[0],'...',str(v[-1])[:900])
print(cost.most_common(4)); [print(x) for x in ex]
