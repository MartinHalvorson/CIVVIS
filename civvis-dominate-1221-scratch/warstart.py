import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/logs/'
allc=collections.Counter(); rows=[]
for f in sorted(glob.glob(S+'*/events.jsonl')):
    prev={}; seen=-1; starts=[]
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t==seen: continue
        seen=t
        for r in e.get('rivals',[]):
            k=r.get('player',r.get('id')); p=prev.get(k)
            if r.get('at_war') and p and not p.get('at_war'): starts.append((t,k,r['civ'][13:],p.get('diplomatic_state'),p.get('alliance_type'),r.get('military'),e.get('military')))
            prev[k]=r
    ours=collections.defaultdict(list)
    try:
        for l in open(f.replace('events.jsonl','decisions.jsonl'),errors='replace'):
            if 'WAR' not in l: continue
            d=json.loads(l); 
            for o in d.get('orders') or (d.get('decision') or {}).get('orders') or []:
                v=str(o.get('verb'))
                if 'WAR' in v and 'NEVER' not in v and 'POLICY' not in v and 'UNIT_' not in v and 'BUILDING' not in v and 'WARLORD' not in v: allc[(o.get('kind'),v)]+=1; ours[d.get('turn')].append((o.get('kind'),v,o.get('subject')))
    except FileNotFoundError: pass
    for s in starts:
        near=[x for t in range(s[0]-2,s[0]+1) for x in ours.get(t,[])]
        rows.append((f.split('/')[-2][-16:],s,near[:3]))
print(allc.most_common(15)); 
late=[r for r in rows if r[1][0]>=135]
for r in late: print(*r)
print(len(rows),'war starts;',len(late),'after t135; with an order of ours near:',sum(bool(r[2]) for r in rows),sum(bool(r[2]) for r in late))
