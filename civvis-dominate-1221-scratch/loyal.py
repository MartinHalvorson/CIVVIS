import json,glob,collections,re
S='/Users/civvis/civvis-dominate-1221-scratch/'
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    r=f.split('/')[-2]; H=collections.defaultdict(list); seen=set(); lastseen={}; gov={}; pol={}; G=collections.defaultdict(list)
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t)
            for c in e['cities']: H[c['id']].append((t,c['loyalty'],c['loyalty_per_turn'],c['pop'],len(c['buildings']),'MONUMENT' in str(c['buildings']))); lastseen[c['id']]=(t,c['name'],c['x'],c['y'])
            g=e.get('governors') or []; gov[t]=g; pol[t]=e.get('policies') or e.get('slots') or []
    end=max(seen) if seen else 0
    for i,(t,n,x,y) in lastseen.items():
        h=H[i]
        if t<end and h[-1][1] is not None and h[-1][1]<30 and h[-1][2]<0:
            st=next((k for k in range(len(h)-1,-1,-1) if h[k][2]>=0),-1)+1
            print(r[11:],n,(x,y),'held since t',h[0][0],'draining from t',h[st][0],'at',round(h[st][1]),'lost t',t+1,'warning',t+1-h[st][0],'turns; rate',[round(q[2],1) for q in h[st:]][:12],'monument',h[-1][5],'pop',h[-1][3])
            gg=[str(q)[:160] for q in gov[t]]; print('    governors:',gg[:7])
