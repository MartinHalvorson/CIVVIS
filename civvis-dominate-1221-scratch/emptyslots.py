import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
W={'BUILDING_APADANA','BUILDING_GREAT_LIBRARY','BUILDING_HERMITAGE','BUILDING_OXFORD_UNIVERSITY','BUILDING_BOLSHOI_THEATRE','BUILDING_BROADWAY'}
C=collections.Counter(); jobs=[]
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; wpos={(w['x'],w['y']):w['type'] for c in e['cities'] for w in c.get('wonders') or [] if isinstance(w,dict)}
        hit=False
        for u in e['units']:
            p=u.get('great_person') or {}
            if u['kind'] not in('UNIT_GREAT_WRITER','UNIT_GREAT_ARTIST','UNIT_GREAT_MUSICIAN'): continue
            pl=p.get('activation_plots') or []
            ws=[wpos[(a['x'],a['y'])] for a in pl if wpos.get((a['x'],a['y'])) in W]
            if ws and not any(a.get('slot_open') for a in pl): C[(run[4:],u['kind'][11:],tuple(sorted(ws)),'empty_slots',p.get('empty_slots'))]+=1; hit=True
        if hit: jobs.append([run,t])
for k,n in C.most_common(): print(n,k)
json.dump(jobs,open('wslot-jobs.json','w')); print(len(jobs),'boards')
