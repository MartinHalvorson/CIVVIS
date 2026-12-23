import json,glob,collections,re,math,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
own=collections.defaultdict(list); miss=collections.Counter()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    pv={}; cb=[]
    for l in open(f,errors='replace'):
        if '"damage_to_defender"' in l and '"kind": "combat"' in l or '"kind":"combat"' in l:
            e=json.loads(l)
            if e.get('ours'): cb.append(e)
        elif '"attacker_total_strength"' in l:
            e=json.loads(l); p=e.get('preview') or {}
            if 'unit' in e and isinstance(p,dict) and 'attacker_total_strength' in p: pv.setdefault((e['turn'],e['unit']),[]).append((p,e.get('verb'),e.get('x'),e.get('y'),e.get('unit_kind')))
    for e in cb:
        a,d=e['attacker'],e['defender']
        if d.get('type')!='unit' or a.get('type')!='unit': continue
        q=[z for z in pv.get((e['turn'],a['id']),[]) if (z[2],z[3])==(d['x'],d['y'])]
        miss['joined' if q else 'none']+=1
        if not q: continue
        p,v=q[-1][:2]; k=a['kind'][5:]
        if e['damage_to_defender']<=0 or e['defender_killed'] or p['damage_to_defender']<=0: continue
        pts=math.log(e['damage_to_defender']/p['damage_to_defender'])/math.log(1.04)
        own[k].append((pts,p['attacker_total_strength'],p['defender_total_strength'],e['damage_to_defender'],p['damage_to_defender'],p['attacker_strength'],p['attacker_strength_modifier'],d['kind'],a['hp'],v))
print(miss)
for k,v in sorted(own.items(),key=lambda z:-len(z[1]))[:26]:
    x=[q[0] for q in v]; print(k,len(x),'actual v host preview, points',round(st.mean(x),1),'spread',round(st.pstdev(x),1))
for k in ('CATAPULT','TREBUCHET','BOMBARD'):
    for q in own[k][:9]: print(k,q[1:],'pts',round(q[0],1))
