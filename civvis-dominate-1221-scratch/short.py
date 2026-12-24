import json,glob,collections,math
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
IZ=('DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HANSA','DISTRICT_OPPIDUM')
def ax(x,y): return x-(y-(y&1))//2, y
def d1(a,b):
    q1,r1=ax(*a); q2,r2=ax(*b); return (abs(q1-q2)+abs(r1-r2)+abs(q1+r1-q2-r2))//2
def alloc(cs,plants,U,order,share=True,partial=True):
    """cs: [(lack,[plants],idx)]; returns allocation list"""
    out=[0]*len(cs); spare=collections.Counter(); left=U
    cnt=collections.Counter(p for _,r in cs for p in r)
    if order=='plant':
        for p in range(plants):
            for i,(lack,r) in enumerate(cs):
                if p not in r: continue
                need=lack-out[i]
                u=min(need,spare[p]); spare[p]-=u; out[i]+=u; need-=u
                n=min(math.ceil(need/4-1e-9),left); left-=n; g=4*n; t=min(g,need); out[i]+=t; spare[p]+=g-t
        return out
    seq=list(range(len(cs)))
    if order=='fewest': seq.sort(key=lambda i:len(cs[i][1]))
    if order=='small': seq.sort(key=lambda i:cs[i][0])
    if order=='big': seq.sort(key=lambda i:-cs[i][0])
    for i in seq:
        lack,r=cs[i]; need=lack
        if not r: continue
        if share:
            for p in sorted(r,key=lambda p:spare[p]):
                u=min(need,spare[p]); spare[p]-=u; need-=u
        n=min(math.ceil(need/4-1e-9),left)
        if not partial and n<math.ceil(need/4-1e-9): n=0
        left-=n; g=4*n; t=min(g,need); need-=t
        spare[max(r,key=lambda p:cnt[p])]+=g-t
        out[i]=lack-need
    return out
V={'fewest first (ours)':('fewest',True,True),'listed':('listed',True,True),'listed, no spare':('listed',False,True),'listed, whole only':('listed',True,False),'by plant':('plant',True,True),'smallest':('small',True,True),'biggest':('big',True,True)}
def one(f):
    rows={}; W=0; tes=[]
    for l in open(f,errors='replace'):
        if not W and '"width"' in l:
            try: W=json.loads(l).get('width') or 0
            except Exception: pass
        if 'NIKOLA_TESLA' in l and '"action": "activated"' in l: e=json.loads(l); tes.append((e['turn'],(e['x'],e['y'])))
        if '"favor_sources"' in l: e=json.loads(l); rows.setdefault(e['turn'],e)
    W=W or 74; D=lambda a,b:min(d1((a[0]+s,a[1]),b) for s in(-W,0,W)); out=[]
    for t,e in sorted(rows.items()):
        mex=3 if any('MEXICO' in json.dumps(m).upper() and m.get('suzerain')==0 for m in e.get('minors') or []) else 0
        P=[]; other=False
        for c in e['cities']:
            pil=json.dumps(c.get('pillaged_buildings') or [])
            for b in c['buildings']:
                if 'POWER_PLANT' in b and b!='BUILDING_COAL_POWER_PLANT': other=True
                if b=='BUILDING_COAL_POWER_PLANT' and b not in pil:
                    for d in c['districts']:
                        if d['type'] in IZ and d['complete'] and not d.get('pillaged'):
                            at=(d['x'],d['y']); P.append((at,6+mex+(3 if any(a==at and tt<t for tt,a in tes) else 0)))
        if other or not P: continue
        cs=[];act=[];nm=[]
        for c in e['cities']:
            p=c.get('power') or {}
            if p.get('fully_powered_by_active_project'): continue
            lack=(p.get('required') or 0)-(p.get('free') or 0)
            if lack<=0: continue
            cs.append((lack,[i for i,(q,r) in enumerate(P) if D(q,(c['x'],c['y']))<=r])); act.append(p.get('temporary') or 0); nm.append(c['name'])
        if not cs or not any(r and a<l for (l,r),a in zip(cs,act)) or not any(act): continue
        res={}
        for k,(o,s,pa) in V.items(): res[k]=any(alloc(cs,len(P),U,o,s,pa)==act for U in range(0,31))
        out.append((f.split('/')[-2][-17:],t,res,list(zip(nm,cs,act))))
    return out
if __name__=='__main__':
    with Pool(6) as p: R=[r for x in p.map(one,sorted(glob.glob(S+'logs/*/events.jsonl')),chunksize=1) for r in x]
    print(len(R),'boards short of fuel in',len({r[0] for r in R}),'games')
    for k in V: print(f"{k:22}",sum(r[2][k] for r in R),{g[-9:]:f"{sum(r[2][k] for r in R if r[0]==g)}/{sum(r[0]==g for r in R)}" for g in sorted({r[0] for r in R})})
    m=[r for r in R if not r[2]['listed']]; print('listed misses',len(m))
    for r in m[::max(1,len(m)//9)]: print(r[0][-9:],r[1],r[3])
