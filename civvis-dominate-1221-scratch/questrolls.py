# questrolls.py: ranges of the quest rolls by turn, and the targets asked by player era, from logs and recordings
import re,collections,glob,json,os
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'
kinds={'unit type for Train Unit':'unit','district type for Zone':'district','tech type for Trigger':'tech','civic type for Trigger':'civic','class type for Recruit':'gp'}
R=collections.defaultdict(collections.Counter); K=collections.Counter()
for g in ('all1','races1','races2','std1','split6b'):
    L=[l.rstrip('\n').split(', ') for l in open(G+g+'/RandCalls.csv',errors='ignore')]
    for i,c in enumerate(L):
        if len(c)<6: continue
        if c[5]=='Selecting a random new quest':
            nx=L[i+1][5] if i+1<len(L) and len(L[i+1])>5 else ''
            k=next((v for a,v in kinds.items() if a in nx),'none'); K[(int(c[1]),int(c[2]),k)]+=1
        for a,v in kinds.items():
            if a in c[5]: R[v][(int(c[0])//15*15,int(c[1]))]+=1
for r in sorted({k[0] for k in K}): print('range',r,{i:{k[2]:n for k,n in K.items() if k[0]==r and k[1]==i} for i in range(r)})
for v,c in R.items(): print(v,{t:{r:n for (u,r),n in sorted(c.items()) if u==t} for t in sorted({u for u,_ in c})})
A=collections.defaultdict(collections.Counter)
for f in glob.glob(os.path.expanduser('~/civvis-civ6-runs/hotseat/single-20261224*/single-*-p*/events.jsonl')):
    seen=set()
    for l in open(f,errors='ignore'):
        if '"kind":"state"' not in l or '"quests"' not in l: continue
        try: e=json.loads(l,strict=False)
        except Exception: continue
        era=e.get('era') or e.get('player_era')
        for m in e.get('minors',e.get('city_states',[])) or []:
            for q in m.get('quests') or []:
                key=(m.get('player',m.get('id')),q.get('type'),q.get('target'))
                if key in seen: continue
                seen.add(key); A[(q.get('type','')[6:22],min(4,e['turn']//25))][str(q.get('target')).replace('UNIT_','').replace('DISTRICT_','')]+=1
for k in sorted(A): print(k,A[k].most_common(20))
