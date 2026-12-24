import json,glob,collections,math
from multiprocessing import Pool
from short import d1,IZ,S
from co2 import M
L={'COAL':3.28,'OIL':1.96,'URANIUM':0.768}
def alloc(cs,P,U,rule):
    """cs (lack,reach,dist,own); P (at,range,name,per). Returns (given, units burnt, spare)"""
    n=len(cs); out=[0.0]*n; spare=[0.0]*len(P); left=U
    def serve(p,i):
        nonlocal left
        need=cs[i][0]-out[i]; u=min(need,spare[p]); spare[p]-=u; out[i]+=u; need-=u
        if need<=0: return
        k=min(math.ceil(need/P[p][3]-1e-9),left); left-=k; g=k*P[p][3]; t=min(g,need); out[i]+=t; spare[p]+=g-t
    if rule.startswith('plant'):
        ps=list(range(len(P)))
        if 'two' in rule:
            for p in ps:
                for i in range(n):
                    if cs[i][3]==p and p in cs[i][1]: serve(p,i)
        for p in ps:
            c=[i for i in range(n) if p in cs[i][1]]
            if 'own' in rule: c.sort(key=lambda i:cs[i][3]!=p)
            if 'near' in rule: c.sort(key=lambda i:cs[i][2][p])
            for i in c: serve(p,i)
    else:
        cnt=collections.Counter(p for c in cs for p in c[1]); seq=list(range(n))
        if 'fewest' in rule: seq.sort(key=lambda i:len(cs[i][1]))
        if 'ownfirst' in rule: seq.sort(key=lambda i:cs[i][3]<0)
        for i in seq:
            r=cs[i][1]
            if not r: continue
            for p in sorted(r,key=lambda p:spare[p]):
                u=min(cs[i][0]-out[i],spare[p]); spare[p]-=u; out[i]+=u
            if 'best' in rule: b=max(r,key=lambda p:(P[p][3],cnt[p],-p))
            elif 'own' in rule: b=cs[i][3] if cs[i][3] in r else r[0]
            elif 'most' in rule: b=max(r,key=lambda p:(P[p][3],cnt[p],-p))
            else: b=r[0]
            s=spare[b]; spare[b]=0; serve(b,i); spare[b]+=s
    return out,U-left
RULES=['fewest most (ours)','listed first','listed best','listed own','listed ownfirst own','plant','plant own','plant two','plant near']
def one(f):
    rows={}; W=0; tes=[]
    for l in open(f,errors='replace'):
        if not W and '"width"' in l:
            try: W=json.loads(l).get('width') or 0
            except Exception: pass
        if 'NIKOLA_TESLA' in l and '"action": "activated"' in l: e=json.loads(l); tes.append((e['turn'],(e['x'],e['y'])))
        if '"favor_sources"' in l: e=json.loads(l); rows.setdefault(e['turn'],e)
    W=W or 74; D=lambda a,b:min(d1((a[0]+s,a[1]),b) for s in(-W,0,W)); out=[]; G={}
    for t,e in sorted(rows.items()):
        mex=3 if any('MEXICO' in json.dumps(m).upper() and m.get('suzerain')==0 for m in e.get('minors') or []) else 0
        mag=[(g['x'],g['y']) for g in e.get('governors') or [] if g.get('established') and any('INDUSTRIALIST' in p for p in g.get('promotions') or [])]
        P=[]; other=False
        for c in e['cities']:
            pil=json.dumps(c.get('pillaged_buildings') or [])
            for b in c['buildings']:
                if 'POWER_PLANT' in b and b!='BUILDING_COAL_POWER_PLANT': other=True
                if b=='BUILDING_COAL_POWER_PLANT' and b not in pil:
                    for d in c['districts']:
                        if d['type'] in IZ and d['complete'] and not d.get('pillaged'):
                            at=(d['x'],d['y']); P.append((at,6+mex+(3 if any(a==at and tt<t for tt,a in tes) else 0),c['name'],5 if (c['x'],c['y']) in mag else 4))
        if other or not P: continue
        cs=[];act=[]
        for c in e['cities']:
            p=c.get('power') or {}
            if p.get('fully_powered_by_active_project'): continue
            lack=(p.get('required') or 0)-(p.get('free') or 0)
            if lack<=0: continue
            di=[D(q[0],(c['x'],c['y'])) for q in P]; own=[i for i,x in enumerate(P) if x[2]==c['name']]
            cs.append((lack,[i for i,q in enumerate(P) if di[i]<=q[1]],di,own[0] if own else -1)); act.append(p.get('temporary') or 0)
        if not any(act): continue
        G[t]=(cs,P,act,e)
        if any(c[1] and a<c[0] for c,a in zip(cs,act)):
            res={}
            for r in RULES: res[r]=any(alloc(cs,P,U,r)[0]==act for U in range(0,31))
            out.append(('short',f.split('/')[-2][-9:],t,res,any(p[3]==5 for p in P),[(c[0],c[1],c[3]) for c in cs],act))
    fu=lambda e:collections.Counter(M[u['kind']][0][9:] for u in e['units'] if u['kind'] in M for _ in range(M[u['kind']][1]))
    for t in G:
        if t+1 not in G or t+2 not in rows: continue
        a,b,c=G[t],G[t+1],rows[t+2]
        if any((x.get('climate') or {}).get('co2_ours') is None for x in(a[3],b[3],c)): continue
        ua=fu(a[3])
        if ua!=fu(b[3]) or ua['URANIUM'] or a[2]!=b[2] or [x[:2] for x in a[0]]!=[x[:2] for x in b[0]] or any(p[3]==5 for p in a[1]): continue
        if any(x<y[0] for x,y in zip(a[2],a[0]) if y[1]): continue
        lumps=((c['climate']['co2_ours']-a[3]['climate']['co2_ours'])/2-ua['COAL']*L['COAL']-ua['OIL']*L['OIL'])/L['COAL']/2
        v={r:alloc(a[0],a[1],99,r)[1] for r in RULES}
        out.append(('burn',f.split('/')[-2][-9:],t,{r:abs(lumps-x)<.33 for r,x in v.items()},len(set(v.values()))>1,lumps,v))
    return out
if __name__=='__main__':
    with Pool(6) as p: R=[r for x in p.map(one,sorted(glob.glob(S+'logs/*/events.jsonl')),chunksize=1) for r in x]
    sh=[r for r in R if r[0]=='short']; bu=[r for r in R if r[0]=='burn']; di=[r for r in bu if r[4]]
    print('short',len(sh),'with Magnus',sum(r[4] for r in sh),'| burn',len(bu),'rules differ on',len(di))
    for r in RULES: print(f"{r:22} who {sum(x[3][r] for x in sh):4} (Magnus {sum(x[3][r] for x in sh if x[4])}) | burn {sum(x[3][r] for x in bu):4} | where they differ {sum(x[3][r] for x in di)}")
    for best in ('plant','plant own','plant two'):
        m=[r for r in sh if not r[3][best]]; print(best,'misses',collections.Counter(r[1] for r in m))
    for r in m[::max(1,len(m)//7)]: print(r[1],r[2],r[4],r[5],r[6])
