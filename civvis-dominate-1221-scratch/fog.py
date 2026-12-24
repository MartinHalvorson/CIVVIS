# fog.py: an unseen plot beside seen ones: how often it turns out to be land, by what its seen neighbours are (Civ's odd-row offset grid)
import json,glob,collections,sys
def nb(x,y): 
    o=[(1,0),(-1,0)]+([(0,1),(1,1),(0,-1),(1,-1)] if y%2 else [(-1,1),(0,1),(-1,-1),(0,-1)])
    return [(x+a,y+b) for a,b in o]
WAT=('COAST','OCEAN'); T=collections.defaultdict(lambda:[0,0,0]); NG=0
fs=[f for f in glob.glob('/Users/civvis/civvis-civ6-runs/hotseat/single-*/*-p[1-5]/events.jsonl')]+glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')
for f in fs:
    first={}; ter={}
    for l in open(f,errors='ignore'):
        if '"tiles' not in l: continue
        try: e=json.loads(l,strict=False)
        except: continue
        if not isinstance(e.get('plots'),list): continue
        for k in e['plots']:
            x=(k['x'],k['y'])
            if x not in first: first[x]=e.get('turn',1); ter[x]=(k.get('t') or '').replace('TERRAIN_','')
    if len(first)<400: continue
    NG+=1
    # ask at turns 15, 25, 35: every plot unseen then with a seen neighbour, seen later
    for t in (15,25,35):
        for x,ft in first.items():
            if ft<=t or not ter[x]: continue
            s=[ter[n] for n in nb(*x) if n in first and first[n]<=t]
            if not s: continue
            w=sum(any(q in z for q in WAT) for z in s); o=sum('OCEAN' in z for z in s); r=T[(len(s) if len(s)<4 else 4,'all sea' if w==len(s) else 'all land' if w==0 else 'mixed',o>0)]
            r[0]+=1; land=not any(q in ter[x] for q in WAT); r[1]+=land; r[2]+=land and 'MOUNTAIN' not in ter[x]
print('games',NG)
for k,(n,l,p) in sorted(T.items()): print('seen neighbours %s%s, %s, ocean among them %s: %d plots, land %.0f%%, open to a city %.0f%%'%(k[0],'+' if k[0]==4 else '',k[1],k[2],n,100*l/n,100*p/n))
