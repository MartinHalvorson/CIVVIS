# fog2.py: a plot with no seen neighbour: how often it is land, by what the seen plots two (then three) tiles away are
import json,glob,collections
def cube(x,y): q=x-(y-(y&1))//2; return q,y
def dist(a,b): 
    (q,r),(s,t)=cube(*a),cube(*b); return max(abs(q-s),abs(r-t),abs(q+r-s-t))
ring={}
def around(x,y,k):
    key=(y&1,k)
    if key not in ring: ring[key]=[(a,b) for a in range(-k-1,k+2) for b in range(-k,k+1) if dist((10,10+(y&1)),(10+a,10+(y&1)+b))==k]
    return [(x+a,y+b) for a,b in ring[key]]
WAT=('COAST','OCEAN'); T=collections.defaultdict(lambda:[0,0])
fs=glob.glob('/Users/civvis/civvis-civ6-runs/hotseat/single-*/*-p[1-5]/events.jsonl')+glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')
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
    for t in (15,25,35):
        for x,ft in first.items():
            if ft<=t or not ter[x]: continue
            if any(n in first and first[n]<=t for n in around(*x,1)): continue
            for k in (2,3):
                s=[ter[n] for n in around(*x,k) if n in first and first[n]<=t]
                if s: break
            else: k=4; s=[]
            w=sum(any(q in z for q in WAT) for z in s); o=any('OCEAN' in z for z in s)
            kind='nothing seen' if not s else 'all sea with ocean' if w==len(s) and o else 'all coast' if w==len(s) else 'all land' if w==0 else 'mixed with ocean' if o else 'mixed'
            r=T[(k,kind)]; r[0]+=1; r[1]+=not any(q in ter[x] for q in WAT)
for k,(n,l) in sorted(T.items()): print('nearest seen %s tiles off: %s: %d plots, land %.0f%%'%(k[0] if k[0]<4 else '4+',k[1],n,100*l/n))
