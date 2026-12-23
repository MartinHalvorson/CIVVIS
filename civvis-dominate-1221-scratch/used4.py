# used4.py: what changed in the host's own city figures the turn after Tesla, Paxton, Aalto or Lovelace retired
import json,re,glob,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
W=('JOSEPH_PAXTON','ALVAR_AALTO','ADA_LOVELACE')
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    hits=[]
    for l in open(f,errors='replace'):
        if '"gp"' in l and '"activated"' in l and any(w in l for w in W):
            e=json.loads(l)
            if e.get('kind')=='gp' and e.get('action')=='activated': hits.append((e['turn'],e['individual'][24:],e.get('x'),e.get('y')))
    if not hits: continue
    run=f.split('/')[-2]; st=y.load_states(f.rsplit('/',1)[0])
    for t,who,x,yy in hits:
        print('##',run,who,'turn',t,'at',(x,yy))
        a,b=st.get(t),st.get(t+1) or st.get(t+2)
        if not a or not b: print('  no frames',t); continue
        A={c['id']:c for c in a['cities']}
        keys=[k for k in b['cities'][0] if re.search('amenit|entertain|appeal|district_cap|districts_allowed|max_district|housing_from_great',k)]
        if who.startswith('JOS') or who.startswith('ALV') or who.startswith('ADA'):
            for c in b['cities']:
                o=A.get(c['id']); 
                if not o: continue
                d={k:(o.get(k),c.get(k)) for k in keys if o.get(k)!=c.get(k) and not isinstance(c.get(k),(list,dict))}
                if d: print('  ',c['name'],(c['x'],c['y']),d)
            print('   keys',keys)
        else:
            for c in b['cities']:
                o=A.get(c['id'])
                if not o: continue
                g=lambda c:re.findall(r'\+(\d+) from ([A-Z][a-z]+(?: Power Plant)?|Electronics Factory)',str((c.get('yield_sources') or {}).get('production') or c.get('yield_sources')))
                fa={n:v for v,n in g(o) if 'Factory' in n or 'Plant' in n}; fb={n:v for v,n in g(c) if 'Factory' in n or 'Plant' in n}
                print('  ',c['name'],(c['x'],c['y']),fa,'->',fb)
