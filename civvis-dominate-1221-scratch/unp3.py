import sys,json,collections
sys.path.insert(0,'tools'); import civ6_events as e
logs=e.recent_games(e.RUN_ROOT,40)
c=collections.Counter(); ex={}; 
for p in logs:
    rows=[json.loads(l) for l in open(p) if l.strip().startswith('{')]
    comb=[r for r in rows if r.get('kind')=='combat']
    strikes={}
    for r in rows:
        if r.get('kind')=='strike': strikes[(r.get('turn'),r.get('unit') or r.get('subject') or r.get('id'))]=r
    for r in rows:
        if r.get('kind')=='order_failed' and r.get('reason')=='attacker_unproven':
            t,s=r['turn'],r['subject']
            at=[x for x in comb if (x.get('attacker') or {}).get('id')==s and abs(x['turn']-t)<=1]
            df=[x for x in comb if (x.get('defender') or {}).get('id')==s and abs(x['turn']-t)<=1]
            same=[x for x in at if x['turn']==t]
            k=('as attacker same turn' if same else 'as attacker other turn' if at else 'only as defender' if df else 'nowhere')
            st=strikes.get((t,s)); tgt=(st.get('x'),st.get('y')) if st else None
            if same: 
                d=same[0]['defender']; k+=' | target '+('same' if tgt==(d.get('x'),d.get('y')) else 'none in strike' if not st else 'differs' if d.get('x') is not None else 'has no xy')
            c[(r['verb'],k)]+=1; ex.setdefault(k,(p.parent.name,t,s,tgt,json.dumps((same or at or df or [None])[0])[:650]))
for k,v in c.most_common(): print(v,k)
for k,v in ex.items(): print('\n',k,v)
