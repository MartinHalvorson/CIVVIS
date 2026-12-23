import json,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
b=json.load(open(S+'blowsg2.json'))
runs=collections.defaultdict(list)
for r in b:
    txt=json.dumps(r[2]['defender_text'])
    if 'Oligarchy' in txt: runs[r[0]].append(r)
c=collections.Counter(); byciv=collections.Counter(); g=collections.Counter()
for run,rs in runs.items():
    gov={}  # (turn,civ)->government
    for line in open(S+'logs/'+run+'/events.jsonl',errors='replace'):
        if '"rivals"' not in line or '"state"' not in line: continue
        try: e=json.loads(line)
        except Exception: continue
        if e.get('kind')!='state': continue
        for v in e.get('rivals') or []:
            gov[e['turn'],v.get('civ')]=(v.get('government'),tuple(v.get('policies') or ()) , sorted(k for k in v if 'gov' in k or 'polic' in k))
    for r in rs:
        l=r[2]; w=l['model'][1]-l['host'][1]
        tag='same' if abs(w)<.5 else 'off4' if abs(w+4)<.5 else 'other'
        civ=l['civs'][1]; k=[v for (t,cv),v in gov.items() if t==l['turn'] and cv and civ.lower().replace(' ','_') in cv.lower().replace('civilization_','')]
        g[tag,k[0][0] if k else 'no rival row']+=1
        byciv[tag,civ]+=1
        if tag=='off4': c[l['defender']]+=1
for k,v in sorted(g.items(),key=lambda x:-x[1]): print(k,v)
print(c.most_common(12)); print(byciv.most_common(14))
