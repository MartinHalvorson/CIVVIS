import json,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; B=json.load(open(S+'pa_cs.json')); q=C(); byrun=collections.defaultdict(C); noti=C()
for r,v in B.items():
    for e in v:
        if 'compared' in e: continue
        t=' '.join(sum(((e['attacker_text'] or {}).values()),[])) if e['attacker_text'] else ''
        m=re.search(r'([+-]\d+) Intel on',t); d=round(e['model'][0]-e['host'][0]); k='city' if e['defender']=='city' else 'unit'
        if m: q[k,int(m.group(1)),d]+=1; byrun[r[11:],tuple(e['civs'])][k,int(m.group(1)),d]+=1
        else: noti[k,d]+=1
print(sorted(q.items(),key=lambda x:-x[1])[:20]); print('no intel line',noti.most_common(10))
for k,v in sorted(byrun.items(),key=lambda x:-sum(x[1].values()))[:14]: print(k,dict(v))
