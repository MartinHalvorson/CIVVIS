import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
exec(open(S+'barb.py').read().split("c=collections.Counter()")[0].split("S='")[0]); 
src=open(S+'barb.py').read(); exec(src[src.index('def nb'):src.index('c=collections')])
c=collections.Counter(); rows=[]; shown=0
for f in glob.glob(S+'logs/*/events.jsonl'):
    st=None; raw=None; run=f.split('/')[-2]; first={}
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None or e.get('verb')!='ATTACK': continue
        new=st is None; st=st or json.loads(raw)
        if not shown: shown=1; print([k for k in st if 'civic' in k or 'player' in k or 'major' in k],[k for k in (st.get('rivals') or [{}])[0] if 'civic' in k])
        p=e.get('preview') or {}; d=json.dumps(p.get('defender_modifier_text') or {}); x,y=e.get('x'),e.get('y')
        hs=[u for u in st.get('hostiles') or [] if u.get('combat',0)>0]
        me=[u for u in hs if (u['x'],u['y'])==(x,y)]
        if not me: continue
        near=[u for u in hs if (u['x'],u['y']) in nb(x,y)]
        if not near: continue
        named='Support' in d
        def has(cs): return any('MILITARY_TRADITION' in str(q) for q in (cs or []))
        ours=has(st.get('civics')); rv=st.get('rivals') or []
        them=[has(v.get('civic_names') or v.get('civics') if isinstance(v.get('civic_names') or v.get('civics'),list) else []) for v in rv]
        rows.append((run,e['turn'],named,ours,sum(them),len(rv)))
        c[('named' if named else 'not'),'we have' if ours else 'we lack',f'{sum(them)} of {len(rv)} met']+=1
for k,v in sorted(c.items(),key=str): print(v,k)
byrun=collections.defaultdict(list)
for r in rows: byrun[r[0]].append(r[1:])
for k,v in list(byrun.items()):
    fl=[(a,b) for a,b in zip(v,v[1:]) if a[1]!=b[1]]
    if fl: print(k[11:],fl)
