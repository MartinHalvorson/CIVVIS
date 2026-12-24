import json,glob,os,collections,statistics as st
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
def band(t): return '%03d'%(t//40*40)
C=collections.defaultdict(collections.Counter); gp=[]; pro=[]; bld=[]; civ=collections.Counter(); gold=collections.defaultdict(list); kinds=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; run=os.path.basename(d)[7:]; seen={}; pend={}; still={}
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; b=band(t); c=C[b]; c['turns']+=1; c['cities']+=len(e['cities']); gold[b].append(e['gold'])
        c['trade_cap']+=e.get('trade_capacity') or 0; c['routes']+=len(e.get('trade_routes') or []) if isinstance(e.get('trade_routes'),list) else (e.get('trade_routes') or 0)
        c['spy_cap']+=e.get('spy_capacity') or 0
        now=set(); live=set()
        for u in e['units']:
            k=u['kind'][5:]; i=u['id']
            if k=='SPY': c['spies']+=1
            if k=='TRADER': c['traders']+=1
            if k.startswith('GREAT_'):
                now.add(i); seen.setdefault(i,[k,t,t])[2]=t
            if k=='BUILDER':
                c['builders']+=1; p=(u['x'],u['y'],u['build_charges']); live.add(i)
                s=still.get(i); still[i]=(p,s[1]+1 if s and s[0]==p else 1)
                if still[i][1]>=5: c['builders still 5+']+=1
            if u.get('combat') and not k.startswith('GREAT'):
                c['soldiers']+=1; lv=u.get('level') or 1; need=15*lv*(lv+1)/2
                if u['xp']>=need:
                    c['promotable']+=1; pend[i]=pend.get(i,0)+1
                    if pend[i]>=3: c['promotable 3+']+=1
                else: pend.pop(i,None)
                if u['maintenance']: c['upkeep']+=u['maintenance']
        for i in list(seen):
            if i not in now: k,a,z=seen.pop(i); gp.append((z-a+1,run,k,a,z))
    for i,(k,a,z) in seen.items(): gp.append((z-a+1,run,k,a,z))
for b in sorted(C):
    c=C[b]; n=c['turns']; print(b,{k:round(v/n,2) for k,v in c.items() if k!='turns'},'gold median',round(st.median(gold[b])))
k=collections.defaultdict(list)
for g in gp: k[g[2]].append(g[0])
for x,v in k.items(): print(x,len(v),'median turns held',st.median(v),'20+',sum(q>=20 for q in v))
for g in sorted(gp,reverse=True)[:25]: print(*g)
