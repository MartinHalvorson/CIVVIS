import json,glob,os,collections,re
R=os.path.expanduser('~/civvis-civ6-runs/control/'); C=collections.Counter(); ex=[]; games=collections.Counter()
runs=sorted((d for d in os.listdir(R) if d.startswith('civvis-t')),key=lambda d:d[-22:])[-90:]
for d in runs:
    p=R+d+'/events.jsonl'
    if not os.path.exists(p): continue
    for l in open(p,errors='replace'):
        if 'levy' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        k=e.get('kind')
        if k=='state': continue
        s=json.dumps(e)
        C[(k,str(e.get('reason') or e.get('result') or e.get('verb'))[:40])]+=1; games[d]+=1
        if len(ex)<200: ex.append((d[-20:],s))
print(len(runs),'runs;',len(games),'with levy events'); 
for k,v in C.most_common(30): print(v,k)
seen=set()
for d,s in ex:
    m=re.search(r'levy_refused_\d+|levy_[a-z_]+',s); t=m[0] if m else s[:20]
    if t in seen: continue
    seen.add(t); print(d,s[:520])
