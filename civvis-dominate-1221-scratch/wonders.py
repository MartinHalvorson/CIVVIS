import sys,json,glob,statistics as st,sqlite3; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from camps import dist
H='/Users/civvis/civvis-civ6-runs/hotseat/'
c=sqlite3.connect('/private/tmp/claude-501/s/719078241382/scratchpad/dg.sqlite'); nw={r[0] for r in c.execute("select FeatureType from Features where NaturalWonder=1")}
maps={}
for run in sorted(glob.glob(H+'single-2026122[45]T*')):
    S={}; W={}; wd=0; land=set(); name=None
    for f in sorted(glob.glob(run+'/*-p[1-5]/events.jsonl')):
        for l in open(f,errors='ignore'):
            if '"plots"' in l or ('"kind":"state"' in l and f not in S):
                try: e=json.loads(l,strict=False)
                except Exception: continue
                if isinstance(e.get('plots'),list):
                    for q in e['plots']:
                        if q.get('f') in nw: W[q['x'],q['y']]=q['f']
                        if q.get('t'): wd=max(wd,q['x']+1); land.add((q['x'],q['y'])) if not('COAST' in q['t'] or 'OCEAN' in q['t']) else 0
                elif e.get('cities'): S[f]=(e['cities'][0]['x'],e['cities'][0]['y'])
    if len(S)<5 or len(set(W.values()))<4: continue
    k=tuple(sorted(W)); 
    if k in maps: continue
    maps[k]=[min(dist(s,w,wd) for w in W) for s in S.values()]
    print(run.split('/')[-1],'width',wd,'land',len(land),'wonders',{f:sum(1 for v in W.values() if v==f) for f in set(W.values())},'start to nearest wonder tile',sorted(maps[k]))
D=sorted(x for v in maps.values() for x in v); print(len(maps),'maps; median',st.median(D),'quartiles',D[len(D)//4],D[3*len(D)//4],'within 6:',sum(x<=6 for x in D)/len(D))
