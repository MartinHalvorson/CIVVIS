import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
C=collections.Counter(); first={}
for d in glob.glob(S+'civvis-*'):
    who=None; seen=set(); last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if who is None and '"kind": "seat"' in l: who=json.loads(l).get('leader')
        if '"favor_sources"' not in l or 'UNIT_MISSIONARY' not in l: continue
        e=json.loads(l)
        if e.get('frame'): continue
        for u in e['units']:
            if u.get('kind')=='UNIT_MISSIONARY' and u['id'] not in seen:
                seen.add(u['id']); ch=next((u[k] for k in u if 'spread' in k),None); C[(who,ch)]+=1
                if who=='LEADER_CHANDRAGUPTA' and len(first)<2: first[u['id']]=u; print(e['turn'],u)
for k,v in sorted(C.items(),key=str): print(k,v)
