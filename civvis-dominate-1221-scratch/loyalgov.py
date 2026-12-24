import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/'
tot=collections.Counter()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    r=f.split('/')[-2]; C={}; Gv={}; seen=set()
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t); C[t]={c['id']:(c['name'],c['loyalty'],c['loyalty_per_turn']) for c in e['cities']}; Gv[t]=[(g.get('type') or g.get('id') or g.get('kind') or g.get('name'),g.get('city'),g.get('established'),g.get('turns_on_site')) for g in e.get('governors') or []]
    if not seen: continue
    end=max(seen); T=sorted(seen); last={}
    for t in T:
        for i in C[t]: last[i]=t
    for i,t in last.items():
        n,L,p=C[t][i]
        if not(t<end and L is not None and L<30 and p<0): continue
        st=t
        while st-1 in C and i in C[st-1] and C[st-1][i][2]<0: st-=1
        here=[(k,[g for g in Gv[k] if g[1]==i]) for k in range(st,t+1) if k in Gv]; there=[k for k,g in here if g]; est=[k for k,g in here if any(x[2] for x in g)]
        tot['cities']+=1; tot['governor ever there']+=bool(there); tot['established']+=bool(est)
        print(r[11:],n,'t',st,'-',t,'governors held',len(Gv[t]),[str(g[0]).replace('GOVERNOR_','') for g in Gv[t]],'| in this city on',there[:20],'established',est[:3])
print(tot)
