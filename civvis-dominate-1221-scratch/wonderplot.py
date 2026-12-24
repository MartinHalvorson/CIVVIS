import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); ex=[]; can=collections.Counter()
W={'BUILDING_APADANA':2,'BUILDING_GREAT_LIBRARY':2,'BUILDING_HERMITAGE':4,'BUILDING_OXFORD_UNIVERSITY':2,'BUILDING_BOLSHOI_THEATRE':2,'BUILDING_BROADWAY':3}
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]; own=collections.Counter()
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; wpos={}
        for c in e['cities']:
            for w in c.get('wonders') or []:
                if isinstance(w,dict): wpos[(w['x'],w['y'])]=w['type']; own[w['type']]+=1
        for u in e['units']:
            p=u.get('great_person') or {}
            if u['kind'] not in('UNIT_GREAT_WRITER','UNIT_GREAT_ARTIST','UNIT_GREAT_MUSICIAN'): continue
            w=wpos.get((u['x'],u['y']))
            if w in W: can[(w,u['kind'][11:],p.get('can_activate'))]+=1
            pl=p.get('activation_plots') or []
            if any(wpos.get((a['x'],a['y'])) in W for a in pl) and not any(a.get('slot_open') for a in pl): C[(run[:19],u['kind'][11:])]+=1
print('standing on such a Wonder',dict(can)); print('person-turns with a Wonder plot offered and no open slot anywhere',sum(C.values()),dict(C))
