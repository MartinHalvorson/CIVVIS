import json,glob,collections,math,itertools
from multiprocessing import Pool
from short import d1,IZ,S
K={'BUILDING_COAL_POWER_PLANT':('COAL',4),'BUILDING_FOSSIL_FUEL_POWER_PLANT':('OIL',4),'BUILDING_POWER_PLANT':('URANIUM',16)}
def deal(cs,P,order,U,mc):
    out=[0.0]*len(cs); left=dict(U)
    for p in order:
        sp=0.0
        for i in sorted((i for i in range(len(cs)) if p in cs[i][1]),key=lambda i:cs[i][2]!=p):
            per=P[p][4]+(i==mc); need=cs[i][0]-out[i]; u=min(need,sp); sp-=u; out[i]+=u; need-=u
            if need<=0: continue
            k=min(math.ceil(need/per-1e-9),left[P[p][3]]); left[P[p][3]]-=k; t=min(k*per,need); out[i]+=t; sp+=k*per-t
    return out
def go(f):
    rows={}; W=0; tes=[]; o=[]
    for l in open(f,errors='replace'):
        if not W and '"width"' in l:
            try: W=json.loads(l).get('width') or 0
            except Exception: pass
        if 'NIKOLA_TESLA' in l and '"action": "activated"' in l: e=json.loads(l); tes.append((e['turn'],(e['x'],e['y'])))
        if '"favor_sources"' in l: e=json.loads(l); rows.setdefault(e['turn'],e)
    W=W or 74; D=lambda a,b:min(d1((a[0]+s,a[1]),b) for s in(-W,0,W))
    for t,e in sorted(rows.items()):
        mex=3 if any('MEXICO' in json.dumps(m).upper() and m.get('suzerain')==0 for m in e.get('minors') or []) else 0
        mag=[(g['x'],g['y']) for g in e.get('governors') or [] if g.get('established') and any('INDUSTRIALIST' in p for p in g.get('promotions') or [])]
        P=[]
        for c in e['cities']:
            pil=json.dumps(c.get('pillaged_buildings') or [])
            for b in c['buildings']:
                if b in K and '"%s"'%b not in pil:
                    for d in c['districts']:
                        if d['type'] in IZ and d['complete'] and not d.get('pillaged'):
                            at=(d['x'],d['y']); P.append((at,6+mex+(3 if any(a==at and tt<t for tt,a in tes) else 0),c['name'],*K[b]))
        kinds={p[3] for p in P}
        if kinds<={'COAL'}: continue
        cs=[];act=[];mc=None
        for c in e['cities']:
            p=c.get('power') or {}
            lack=(p.get('required') or 0)-(p.get('free') or 0)
            if p.get('fully_powered_by_active_project') or lack<=0: continue
            if (c['x'],c['y']) in mag: mc=len(cs)
            own=[i for i,x in enumerate(P) if x[2]==c['name']]
            cs.append((lack,[i for i,q in enumerate(P) if D(q[0],(c['x'],c['y']))<=q[1]],own[0] if own else -1)); act.append(p.get('temporary') or 0)
        if not any(act): continue
        short=any(c[1] and a<c[0] for c,a in zip(cs,act)); n=range(len(P)); res={}
        rank={'power first':lambda i:-P[i][4],'city order':lambda i:0,'coal first':lambda i:P[i][4]}
        us=[dict(COAL=a,OIL=b,URANIUM=c) for a in (range(16) if 'COAL' in kinds else [0]) for b in (range(16) if 'OIL' in kinds else [0]) for c in (range(8) if 'URANIUM' in kinds else [0])]
        for k,r in rank.items(): res[k]=any(deal(cs,P,sorted(n,key=r),U,mc)==act for U in us)
        o.append((f.split('/')[-2][-9:],t,tuple(sorted(kinds)),short,res))
    return o
if __name__=='__main__':
    with Pool(6) as p: R=[r for x in p.map(go,sorted(glob.glob(S+'logs/*/events.jsonl')),chunksize=1) for r in x]
    T=collections.defaultdict(lambda:collections.Counter())
    for g,t,k,s,res in R:
        T[(k,'short' if s else 'enough')]['n']+=1
        for a,b in res.items(): T[(k,'short' if s else 'enough')][a]+=b
    for k,v in T.items(): print(k,dict(v))
