import json,glob,sys,collections,re
R='/Users/civvis/civvis-civ6-runs/hotseat/'
for run in sys.argv[1:]:
    print('==',run)
    for f in sorted(glob.glob(R+run+'/*-p*/decisions.jsonl')):
        A=collections.Counter(); first={}; fr=collections.Counter(); ex=None
        for l in open(f,errors='ignore'):
            if '"alliance":"' not in l and '"friendship":true' not in l: continue
            try: e=json.loads(l,strict=False)
            except Exception: continue
            for a in e.get('native_actions') or []:
                if a.get('type')=='propose_deal':
                    if a.get('alliance'): A[a['alliance'],a['player']]+=1; first.setdefault((a['alliance'],a['player']),e.get('turn')); ex=ex or a
                    if a.get('friendship'): fr[a['player']]+=1
        print(f.split('-')[-1].split('/')[0],'alliances asked',dict(A),'first',first,'| friendships asked',dict(fr)); 
    for f in sorted(glob.glob(R+run+'/*-p*/events.jsonl'))[:6]:
        K=collections.Counter(); rel={}
        for l in open(f,errors='ignore'):
            if '"kind":"state"' in l:
                e=json.loads(l,strict=False); rv=e.get('rivals') or []
                for r in rv:
                    if r.get('state') or r.get('diplo_state'): rel.setdefault(r.get('player',r.get('id')),[]).append((e['turn'],r.get('state') or r.get('diplo_state')))
                last=rv
            elif 'deal' in l[:400].lower():
                m=re.search(r'"kind":"([^"]*)"',l); K[m.group(1) if m else '?']+=1
        out={}
        for p,x in rel.items():
            y=[]
            for t,s in x:
                if not y or y[-1][1]!=s: y.append((t,s))
            out[p]=y[-6:]
        print(f.split('-')[-1].split('/')[0],dict(K),out or (list(last[0].keys()) if last else None))
