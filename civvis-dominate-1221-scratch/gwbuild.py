import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
mis=collections.Counter(); ok=collections.Counter(); ap=collections.Counter(); ex={}
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; wpos={}
        for c in e['cities']:
            have=set(c['buildings'])|{w['type'] for w in c.get('wonders') or [] if isinstance(w,dict)}
            for w in c.get('wonders') or []:
                if isinstance(w,dict): wpos[(w['x'],w['y'])]=w['type']
            for g in c.get('great_works') or []:
                b=g.get('building')
                if b in have: ok[b]+=1
                else:
                    key=(b,tuple(sorted(x[9:] for x in have if x[9:] in('APADANA','GREAT_LIBRARY','OXFORD_UNIVERSITY','BOLSHOI_THEATRE','HERMITAGE','BROADWAY','SYDNEY_OPERA_HOUSE','MONT_ST_MICHEL','ST_BASILS_CATHEDRAL'))))
                    mis[key]+=1; ex.setdefault(key,(run,t,c['name'],g))
        for u in e['units']:
            p=u.get('great_person') or {}
            if u['kind'] not in('UNIT_GREAT_WRITER','UNIT_GREAT_ARTIST','UNIT_GREAT_MUSICIAN'): continue
            for a in p.get('activation_plots') or []:
                w=wpos.get((a['x'],a['y']))
                if w: ap[(w,u['kind'][11:],a.get('slot_open'))]+=1
print('named rightly',ok.most_common(20)); print('named a building the city lacks')
for k,n in mis.most_common(20): print('  ',n,k,ex[k])
print('wonder plots offered'); [print('  ',n,k) for k,n in ap.most_common(30)]
