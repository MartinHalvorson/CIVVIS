import json,glob,os,collections,statistics as st
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
rows=[]; kinds=collections.Counter(); ex=[]
for d in sorted(glob.glob(S+'civvis-*')):
    run=os.path.basename(d)[7:]; p=d+'/decisions.jsonl'
    if not os.path.exists(p): continue
    O=[]
    for l in open(p,errors='replace'):
        if 'SPY_SIPHON' not in l and 'SPY_STEAL' not in l: continue
        e=json.loads(l); t=int(e['decision']['turn'])
        for o in e['orders']:
            if o['kind']=='unit' and o['verb'] in('SPY_SIPHON_FUNDS','SPY_STEAL_TECH_BOOST'): O.append((t,o['subject'],o['verb']))
    if not O: continue
    T={}; last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']; s=e.get('player') if isinstance(e.get('player'),dict) else e; T[last]=(s.get('gold'),s.get('gold_per_turn') or s.get('net_gold') or 0,{u['id']:(u.get('spy_city'),len(u.get('spy_mission_targets') or [])) for u in e['units'] if u['kind']=='UNIT_SPY'})
        if not ex: ex.append([k for k in s if 'gold' in k])
    for t,i,v in O:
        end=next((q for q in range(t+2,t+14) if q in T and (i not in T[q][2] or T[q][2][i][1])),None)
        if v.endswith('FUNDS') and end:
            j=[round((T[q][0] or 0)-(T[q-1][0] or 0)-(T[q-1][1] or 0)) for q in range(end-1,end+2) if q in T and q-1 in T]
            c=T[end][2].get(i); rows.append((run,t,end-t,'alive' if c else 'gone','stayed' if c and c[0] and T[t][2].get(i) and c[0]==T[t][2][i][0] else 'moved',j))
print(ex); [print(r) for r in rows]
