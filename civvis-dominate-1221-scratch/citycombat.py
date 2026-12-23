import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
C=collections.Counter(); ex={}
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    for l in open(f,errors='replace'):
        if '"district"' not in l or '"kind": "combat"' not in l and '"kind":"combat"' not in l: continue
        e=json.loads(l); a,d=e['attacker'],e['defender']
        k=(a.get('type'),d.get('type'),'ours' if e.get('ours') else 'against us' if e.get('against_us') else 'others','preview' if e.get('preview') else 'no preview')
        C[k]+=1
        if k not in ex or (e.get('preview') and len(ex[k])<2500 and 'wall_hp' in str(d)): ex[k]=json.dumps({q:v for q,v in e.items() if q not in('run','utc','t','ctx','vis_seconds')})
for k,n in C.most_common(): print(n,k)
for k,v in ex.items(): print(k,v[:1300])
