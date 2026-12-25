import sys,json,glob,statistics as st,collections; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from camps import dist
H='/Users/civvis/civvis-civ6-runs/hotseat/'
near=[]; meet=[]
for run in sorted(glob.glob(H+'single-2026122[45]T*')):
    S={}; M={}; W=0
    for f in sorted(glob.glob(run+'/*-p[0-9]/events.jsonl')):
        p=f.split('-p')[-1].split('/')[0]; n=0
        for l in open(f,errors='ignore'):
            if '"kind":"state"' in l:
                try: e=json.loads(l,strict=False)
                except Exception: continue
                if not W: W=(e.get('map') or {}).get('w') or e.get('map_width') or 0
                if p not in S:
                    c=e.get('cities') or []
                    if c: S[p]=(c[0]['x'],c[0]['y'])
                if p not in M and e.get('rivals'): M[p]=e['turn']
                n=e['turn']
                if p in S and p in M or n>40: break
    if len(S)<5: continue
    key=tuple(sorted(S.values()))
    d=[min(dist(S[a],S[b],W or 74) for b in S if b!=a) for a in S]
    near.append((key,d)); meet.append((key,[M.get(p,99) for p in S]))
seen={}
for (k,d),(k2,m) in zip(near,meet): seen[k]=(d,m)
print(len(seen),'maps'); 
D=[x for d,m in seen.values() for x in d]; Me=[x for d,m in seen.values() for x in m]
print('nearest rival start among the seats we see: median',st.median(D),'quartiles',sorted(D)[len(D)//4],sorted(D)[3*len(D)//4],'min',min(D)); print('first rival met: median',st.median(Me),sorted(Me))
