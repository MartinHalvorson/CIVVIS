# surcharge.py: how the lost-forest surcharge moves in every recorded game, against the share of Woods/Rainforest/Marsh gone on known land
import json,glob,os,re,collections
H=os.path.expanduser('~/civvis-civ6-runs/'); D='/Users/civvis/civvis-dominate-1221-scratch/logs/'
fs=sorted(glob.glob(D+'*/events.jsonl')+glob.glob(H+'civvis-t12-*/events.jsonl')+glob.glob(H+'*/civvis-*/events.jsonl')+glob.glob(H+'hotseat/single-20261224T*/*-p1/events.jsonl')); seen=set(); A=collections.Counter(); X=collections.defaultdict(list)
pat=re.compile(r'"turn":(\d+)'); 
for f in fs:
    r=os.path.basename(os.path.dirname(f))
    if r in seen: continue
    seen.add(r); last=None; seq=[]
    for l in open(f,errors='ignore'):
        if '"kind":"state"' not in l or '"co2_surcharge_pct"' not in l: continue
        i=l.index('"climate"'); c=l[i:i+500]; g=lambda k:(lambda m:float(m.group(1)) if m else None)(re.search('"%s":(-?[0-9.]+)'%k,c)); m=re.findall(r'"turn":(\d+)',l)
        v=(g('co2_surcharge_pct'),g('deforestation')); t=int(m[-1]) if m else 0
        if v!=last: seq.append((t,)+v); last=v
    if len(seq)>1: X[r]=seq; A[seq[-1][1]]+=1
print(len(X),'games with a surcharge; final values',dict(A))
P=collections.Counter()
for r,s in X.items():
    for t,a,b in s: P[a,b]+=1
print('pairs (surcharge, level)',sorted(P.items()))
F=sorted(s[1][0] for s in X.values()); print('first turn it is not zero: min',F[0],'median',F[len(F)//2],'max',F[-1])
for r,s in list(X.items())[:14]: print(r[-28:],s[:9])
