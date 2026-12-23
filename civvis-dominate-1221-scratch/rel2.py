import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
t=collections.Counter(); ex=collections.defaultdict(list)
for f in glob.glob(S+'logs/*/events.jsonl'):
    run=f.split('/')[-2]; st=None; raw=None
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None: continue
        st=st or json.loads(raw)
        p=e.get('preview') or {}; d=json.dumps(p.get('defender_modifier_text') or {}); a=json.dumps(p.get('attacker_modifier_text') or {})
        x,y=e.get('x'),e.get('y'); ourcard='POLICY_WARS_OF_RELIGION' in (st.get('policies') or [])
        cs=st.get('cities') or []; c=collections.Counter(q.get('religion') for q in cs if q.get('religion')); om=[r for r,n in c.items() if 2*n>len(cs)]; om=om[0] if om else None
        fo={r['type']:r['founder'] for r in st.get('religions') or []}; of=st.get('founded_religion')
        for v in st.get('rivals') or []:
            us=[u for u in v.get('units') or [] if (u['x'],u['y'])==(x,y) and u.get('combat',0)>0]
            if not us: continue
            tm=v.get('religion'); tf=[r for r,n in fo.items() if n==v['player']]; tf=tf[0] if tf else None
            rel=lambda a,b: 'none' if a is None and b is None else 'a none' if a is None else 'b none' if b is None else 'same' if a==b else 'differ'
            row=('maj us-them',rel(om,tm),'founded',rel(of,tf))
            for who,on,named in(('our card',ourcard,'Wars of Religion:' in a),('their card','Wars of Religion:' in d,True),('Philip','SPAIN' in (v.get('civ') or ''),'"+5 [ICON_Strength] Combat Strength vs. civilizations following another' in d)):
                if on: t[who,row,named]+=1; ex[who,row,named].append((run,e['turn'],of,om,tf,tm,dict(c),len(cs)))
for k,v in sorted(t.items(),key=str): print(v,k); print('     ',ex[k][0])
