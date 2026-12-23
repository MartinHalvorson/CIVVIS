import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
U=json.load(open('/Users/civvis/CIVVIS/data/units.json')); W={'BUILDING_WALLS','BUILDING_CASTLE','BUILDING_STAR_FORT','BUILDING_TSIKHE'}
hyp=collections.defaultdict(C); n=0; ex=[]; fm=collections.defaultdict(C); gv=collections.defaultdict(C); vic=C(); five=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    last=None; prev={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==last: continue
        last=e['turn']
        at=collections.defaultdict(list)
        for u in e['units']: at[u['x'],u['y']].append(u)
        # the turn's base, from its cities with nobody in them
        def rest(c):
            k=sum(1 for d in c['districts'] if d['complete'] and not d['pillaged'] and d['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER','DISTRICT_AQUEDUCT','DISTRICT_BATH','DISTRICT_CANAL','DISTRICT_DAM','DISTRICT_PRESERVE'))
            return 2*k+(3 if c['capital'] else 0)+(3*len(set(c['buildings'])&W) if c['max_wall_damage']>c['wall_damage'] else 0)
        empty=C(round(c['defense']-rest(c)) for c in e['cities'] if not any(U.get(u['kind'][5:].lower(),{}).get('class')=='military' for u in at[c['x'],c['y']]))
        if not empty or len(empty)!=1 or sum(empty.values())<2: continue
        base=next(iter(empty))
        for c in e['cities']:
            g=[u for u in at[c['x'],c['y']] if U.get(u['kind'][5:].lower(),{}).get('class')=='military']
            if len(g)!=1: continue
            u=g[0]; s=u['combat'] or 0; x=round(c['defense']-rest(c),2); n+=1
            form={0:0,1:10,2:17}.get(u.get('formation') if isinstance(u.get('formation'),int) else 0,0)
            hurt=(100-u['hp'])/10
            for name,v in (('plain',s),('formation',s+form),('wounded',s-hurt),('formation+wounded',s+form-hurt)):
                m=max(base,v); hyp[name]['hit' if abs(x-m)<.51 else 'miss']+=1
            if u['hp']<80 and s>base+3: hyp['only hurt: plain']['hit' if abs(x-max(base,s+form))<.51 else 'miss']+=1; hyp['only hurt: wounded']['hit' if abs(x-max(base,s+form-hurt))<.51 else 'miss']+=1
            if abs(x-max(base,s+form-hurt))>1 and len(ex)<14: ex.append((base,x,u['kind'],s,u['hp'],u.get('formation'),len(u['promotions'] or []),c['name'],e['turn']))
            v5=any(g.get('type')=='GOVERNOR_THE_DEFENDER' and g.get('city')==c['id'] and g.get('established') for g in (e.get('governors') or []))
            r=round(x-max(base,s+form-hurt)-(5 if v5 else 0)); vic[v5,r if r in(0,5,-5) else 'other']+=1
            if s+form-hurt>base: gv[e['government'][11:],U[u['kind'][5:].lower()].get('promotion_class')][r]+=1
            if r==5: five[f.split('/')[-2][11:],c['name'],u['kind']]+=1
            fm[str(u.get('formation'))][round(x-max(base,s-hurt))]+=1
print(n); [print(k,dict(v)) for k,v in hyp.items()]; print({k:v.most_common(5) for k,v in fm.items()}); print(vic.most_common(9)); print(five.most_common(6)); [print(k,sum(v.values()),v.most_common(4)) for k,v in sorted(gv.items(),key=lambda k:-sum(k[1].values()))[:24]]
