import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); off=collections.Counter(); odds=collections.defaultdict(list); byv=collections.Counter(); idle=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    run=os.path.basename(d)[7:]; v=json.load(open(d+'/summary.json')).get('victory_target'); orders=collections.defaultdict(dict)
    p=d+'/decisions.jsonl'
    if not os.path.exists(p): continue
    for l in open(p,errors='replace'):
        if 'SPY_' not in l: continue
        try:e=json.loads(l)
        except: continue
        t=int((e.get('decision') or {}).get('turn') or -1)
        for o in e.get('orders') or []:
            if str(o.get('verb')).startswith('SPY_') and o['kind']=='unit': orders[t][o['subject']]=o['verb']
    last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        for u in e['units']:
            if u['kind']!='UNIT_SPY': continue
            m=u.get('spy_mission_targets') or []; o=orders.get(t,{}).get(u['id'])
            home=(u.get('spy_city') or {}).get('player')==0 or not u.get('spy_city')
            if not m: idle[('no missions offered',bool(u.get('moves')))]+=1; continue
            ops={x['op'][19:]:x for x in m}
            if o and o!='SPY_TRAVEL_NEW_CITY':
                k=o[4:]; C[k]+=1; byv[(v,k)]+=1
                if k in('LISTENING_POST','GAIN_SOURCES'):
                    for q,x in ops.items(): off[(k,q)]+=1; odds[(k,q)].append((x['success'],x['fail']))
            elif not o: idle[('offered, no order',home)]+=1
print(C.most_common()); print(idle)
for k,n in off.most_common(24): z=odds[k]; print(n,k,'success %.2f caught %.2f'%(sum(a for a,b in z)/n,sum(b for a,b in z)/n))
print(byv.most_common(24))
