import json,glob,os,collections,sys
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
shown=0
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]
    if not any(x in g for x in sys.argv[1:]): continue
    print('=====',g); O=collections.defaultdict(list); V=collections.defaultdict(list)
    for l in open(d+'/decisions.jsonl',errors='replace'):
        if 'DISTRICT_GOVERNMENT' not in l: continue
        e=json.loads(l); t=int(e['decision']['turn'])
        for o in e['orders']:
            if 'DISTRICT_GOVERNMENT' in str(o.get('verb')): O[t].append((o['kind'],o.get('subject'),o.get('x'),o.get('y'),o['verb'][19:]))
    last=None; prev=None; n=0
    for l in open(d+'/events.jsonl',errors='replace'):
        if 'DISTRICT_GOVERNMENT' in l and '"favor_sources"' not in l and len(l)<3000 and n<14: n+=1; e=json.loads(l); print('   ev',{k:v for k,v in e.items() if k not in('ctx','run','t','utc')})
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; st=[]
        for c in e['cities']:
            x=[q for q in c['districts'] if q.get('type')=='DISTRICT_GOVERNMENT']; h=(c.get('producing') or '')
            if x or 'GOVERNMENT' in h: st.append((c['name'],c['id'],{k:v for k,v in x[0].items() if k not in('damage','max_damage','wall_damage','max_wall_damage')} if x else None,h[:34],c.get('turns_left')))
            m=[b for b in c.get('buildable') or [] if b['t']=='DISTRICT_GOVERNMENT']
            if m and (x or t in O): st.append(('menu',c['name'],{k:v for k,v in m[0].items() if k!='s'}))
        k=json.dumps([st,O.get(t)])
        if (st or t in O) and k!=prev and shown<400: print(t,O.get(t),st); prev=k; shown+=1
