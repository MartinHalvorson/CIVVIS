import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
runs=[]; C=collections.Counter(); ex=[]
for d in sorted(glob.glob(S+'*')):
    seen={}
    try: f=open(d+'/events.jsonl')
    except Exception: continue
    for l in f:
        if '"state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')=='state' and e.get('ctx')=='agent': seen[e.get('turn')]=e
    streak={}
    for t in sorted(seen):
        if t<20: continue
        for c in seen[t].get('cities') or []:
            k=c['id']
            if not c.get('producing'):
                streak.setdefault(k,[]).append((t,c))
            elif k in streak:
                runs.append((d.split('/')[-1][7:],len(streak[k]),streak[k][0][0],streak[k][0][1])); del streak[k]
    for k,v in streak.items(): runs.append((d.split('/')[-1][7:]+' END',len(v),v[0][0],v[0][1]))
print('idle stretches',len(runs),'idle city-turns',sum(r[1] for r in runs))
L=collections.Counter()
for r in runs: L['1' if r[1]==1 else '2-3' if r[1]<4 else '4-9' if r[1]<10 else '10+']+=r[1]
print('city-turns by length of stretch',dict(L))
g=collections.Counter(); 
for r in runs: g[r[0]]+=r[1]
print('by game',g.most_common(12))
for r in sorted(runs,key=lambda r:-r[1])[:14]:
    c=r[3]; print(r[0],'len',r[1],'from t',r[2],c.get('name'),'pop',c.get('pop'),'orig',c.get('original_owner'),'loy',c.get('loyalty'),'dmg',c.get('damage'),'buildable',len(c.get('buildable') or []),[b.get('t') for b in (c.get('buildable') or [])][:6],'prod',c.get('production'),'hash',c.get('producing_hash'))
