import json,glob
S='/Users/civvis/civvis-dominate-1221-scratch/'
want=[('101856Z','Tbilisi',(196,198,210)),('101856Z','Tskhinvali',(193,196,210)),('101856Z','Kutaisi',(199,)),('115503Z','Mikisiw-Wacîhk',(195,198,210)),('145845Z','Skedsmo',(192,196,220)),('145845Z','Namsos',(196,)),('142711Z','Te Hokianga-nui-a-Kupe',(174,178)),('142711Z','Taumutu',(131,135))]
for g,n,ts in want:
    f=[x for x in glob.glob(S+'logs/*/events.jsonl') if x.split('/')[-2].endswith(g)][0]
    rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows[e['turn']]=e
    for t in ts:
        c=[c for c in rows.get(t,{'cities':[]})['cities'] if c['name']==n]
        if not c: print(g,n,t,'absent'); continue
        c=c[0]
        print('\n##',g,n,'t',t,'pop',c.get('population') or c.get('pop'),'yields',{k:round(v,1) for k,v in c['yields'].items()},'loyalty',c.get('loyalty'),c.get('loyalty_per_turn'),'religion',c.get('religion') or c.get('majority_religion'))
        for k in('gold','faith','culture','production'): print('  ',k,(c['yield_sources'] or {}).get(k,'').replace('\n',' | ')[:260])
        print('   buildings',[b[9:] for b in c['buildings']],'pillaged',c.get('pillaged_buildings'),'districts',[d.get('type','')[9:]+('*' if d.get('pillaged') else '')+('' if d.get('complete',True) else '?') if isinstance(d,dict) else d for d in c.get('districts',[])])
        print('   trade',json.dumps([r for r in rows[t].get('trade_routes') or [] if c['id'] in (r.get('origin_city'),r.get('from'),r.get('city'))])[:300])
    print('   gov',rows[ts[0]]['government'],'policies',[p[7:] for p in rows[ts[-1]]['policies']] if ts[-1] in rows else '')
    print('   keys',sorted(c)) if n=='Tbilisi' and c else None
