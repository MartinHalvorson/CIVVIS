import json,os,sys,collections
R=os.path.abspath(sys.argv[1]); b=os.path.basename(R)
for p in ('p1','p2','p3','p4','p5','us'):
    f=f'{R}/{b}-{p}/events.jsonl' if p!='us' else f'{R}/events.jsonl'
    if not os.path.exists(f): continue
    asked=collections.defaultdict(set); G=[]; turns=0; anarchy=set(); decks=collections.defaultdict(list); last='x'; res=[]; lastr='x'; pol=[]; lastp=None
    for l in open(f,errors='replace'):
        if '"order_kind":"government"' in l or '"order_kind":"policy_deck"' in l or '"order_kind":"research"' in l or '"order_kind":"civic"' in l:
            e=json.loads(l)
            asked[e['order_kind']].add((e['turn'],e.get('verb')))
        elif '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']; turns=t; g=e.get('government')
            if g is None and t>15: anarchy.add(t)
            if g!=last: G.append((t,e.get('frame') or 0,g)); last=g
            ps=tuple(sorted(e.get('policies') or []))
            if ps!=lastp: pol.append((t,e.get('frame') or 0,ps,lastp)); lastp=ps
    if turns<20: continue
    s=[]
    for t,fr,g in G:
        ours=any(v==g and t-2<=a<=t for a,v in asked['government'])
        s.append(f"t{t}.{fr} {str(g).replace('GOVERNMENT_','')}"+('' if ours or g is None or t<=2 else ' <-- NOT OURS'))
    print(p,'last turn',turns,'anarchy',sorted(anarchy)); print('    ',' -> '.join(s))
    alien=[]
    for t,fr,ps,prev in pol:
        want=set(); 
        for a,v in asked['policy_deck']:
            if t-3<=a<=t: want|=set((v or '').split(','))
        new=set(ps)-set(prev or ())
        x=[c for c in new if c not in want]
        if x and t>2: alien.append((t,fr,[c.replace('POLICY_','') for c in x]))
    print('     policy cards that appeared without our asking:',len(alien),alien[:9])
