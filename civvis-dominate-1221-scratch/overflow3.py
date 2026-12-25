# With the city's own Production (our state log) as base B: bonus = own-B. H1: ov=e-p-bonus. H2 (ours): the unspent base = B-rem/m.
import sys,json,glob,collections,random; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from overflow import rows
import unicodedata
def norm(s): return unicodedata.normalize('NFD',s).encode('ascii','ignore').decode().upper().replace('LOC_CITY_NAME_','').replace(' ','_').replace("'",'').replace('-','_')
def base(run):
    B={}; 
    for f in glob.glob(run+'/*-p*/events.jsonl'):
        for l in open(f,errors='ignore'):
            if '"state"' not in l: continue
            try: e=json.loads(l,strict=False)
            except Exception: continue
            if e.get('kind')!='state': continue
            t=e.get('turn')
            for c in e.get('cities') or []:
                n=norm(str(c.get('name',''))); y=c.get('yields') or {}
                v=c.get('production', y.get('production') if isinstance(y,dict) else None)
                if v is not None: B.setdefault((n,t),v)
    return B
T=collections.Counter(); S=[]; H=__import__('os').path.expanduser('~/civvis-civ6-runs/hotseat/')
for a in sys.argv[1:]:
    d,run=a.split('='); B=base(H+run); print(d.split('/')[-1],'city-turns with a base',len(B))
    if not B: 
        f=glob.glob(H+run+'/*-p*/events.jsonl')[0]
        for l in open(f):
            if '"kind":"state"' in l: e=json.loads(l,strict=False); print(json.dumps(e['cities'][:1])[:1500]); break
    for c,R in rows(d).items():
        for i,(t,ad,it,cur,need,ov) in enumerate(R):
            if i==0 or not cur>=need>0 or R[i-1][0]!=t-1: continue
            first=abs(cur-ad)<0.06; p=R[i-1][5] if first else 0.0
            for off in (0,-1):
                b=B.get((norm(c),t+off))
                if not b: continue
                own=ad-p; bonus=own-b; m=own/b; e=cur-need; rem=max(0,need-(cur-ad)-p); before=cur-ad+p
                h1=max(0,e-p-max(0,bonus)); h2=(before-need+b) if before>=need else max(0,b-(need-before)/m)
                big=bonus>1
                T[off,big,'n']+=1; T[off,big,'H1']+=abs(h1-ov)<0.6; T[off,big,'ours']+=abs(h2-ov)<0.6; T[off,big,'no strip']+=abs(e-p-ov)<0.6
                if off==-1 and big: S.append((t,c[14:],it,'added',ad,'base',b,'need',need,'cur',cur,'in',p,'ov',ov,'H1',round(h1,1),'ours',round(h2,1)))
for k,v in sorted(T.items()): print(k,v)
random.seed(3)
for s in random.sample(S,min(24,len(S))): print(*s)
