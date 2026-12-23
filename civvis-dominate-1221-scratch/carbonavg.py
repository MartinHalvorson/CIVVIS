import json,glob,re,math,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
sc=collections.Counter(); n=0; per=collections.defaultdict(collections.Counter); bad=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    r=f.split('/')[-2][-22:]; rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); rows.setdefault(e['turn'],e)   # first board of the turn
    pl=None
    for t in sorted(rows):
        a,b=rows.get(t-1),rows[t]
        if not a: continue
        ca,cb=a.get('climate') or {},b.get('climate') or {}
        if None in(ca.get('co2_ours'),cb.get('co2_ours'),ca.get('co2_total'),cb.get('co2_total')): continue
        ours=cb['co2_ours']-ca['co2_ours']; world=cb['co2_total']-ca['co2_total']
        if ours<=0 or world<ours: continue
        m=re.search(r'-(\d+) from Carbon',str(b['favor_sources'])); real=int(m.group(1)) if m else 0
        riv=b.get('rivals') or b.get('players') or []; N=len(riv)+1; n+=1
        for k,avg in(('rivals clean, /6',ours/6),('world/6',world/6),('world/8',world/8),('world/12',world/12)):
            g=min(20,max(0,math.floor((ours-avg)/3))); sc[k]+=g==real; sc[k+' within 1']+=abs(g-real)<=1; per[r][k]+=g==real
        per[r]['n']+=1; per[r]['seen']=N
        if real and world>1.3*ours: lo,hi=ours-3*real-3,ours-3*real; bad.append((r,t,ours,world,real,'players',round(world/max(hi,.1),1),'to',round(world/max(lo,.1),1),N))
print(n,{k:round(v/n,3) for k,v in sc.items()}); [print(r,dict(c)) for r,c in list(per.items())[::3]]; [print(*x) for x in bad[::max(1,len(bad)//18)]]
