import json,glob,os,collections,statistics as st
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
SL={'WRITER':('AMPHITHEATER',),'ARTIST':('MUSEUM_ART',),'MUSICIAN':('BROADCAST_CENTER',)}
rows=[]; tot=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]; seen={}
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; now=set()
        for u in e['units']:
            k=u['kind'][11:]
            if k in SL and u['kind'].startswith('UNIT_GREAT_'):
                g=u.get('great_person') or {}; now.add(u['id']); s=seen.setdefault(u['id'],[run,k,t,t,g.get('individual','')[24:],0,0,0,0]); s[3]=t
                have=any(any(b.startswith('BUILDING_'+x) for x in SL[k]) for c in e['cities'] for b in c['buildings']); menu=any(any(b['t'].startswith('BUILDING_'+x) for x in SL[k]) for c in e['cities'] for b in c.get('buildable') or [])
                making=any(any((c.get('producing') or '').startswith('BUILDING_'+x) for x in SL[k]) for c in e['cities'])
                s[5]+=have; s[6]+=menu; s[7]+=making; s[8]+=bool(g.get('activation_plots'))
        for i in list(seen):
            if i not in now: rows.append(seen.pop(i))
    rows+=seen.values()
for k in SL:
    r=[x for x in rows if x[1]==k]; n=[x[3]-x[2]+1 for x in r]; T=sum(n)
    print(k,len(r),'held turns',T,'median',st.median(n),'| turns with the building standing',sum(x[5] for x in r),'on a menu',sum(x[6] for x in r),'being built',sum(x[7] for x in r),'host offers a plot',sum(x[8] for x in r))
for x in sorted(rows,key=lambda x:x[2]-x[3])[:16]: print(x)
