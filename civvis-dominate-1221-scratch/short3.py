import json,glob,collections,math,itertools
from multiprocessing import Pool
from short import d1,IZ,S
def run(cs,P,U,order,pick,per=4):
    """order: listed | plant ; pick for listed: which plant burns -> own, first, near, most"""
    out=[0]*len(cs); spare=[0]*len(P); left=U
    if order=='plant':
        for p in range(len(P)):
            for i,(lack,r,di,own) in enumerate(cs):
                if p not in r: continue
                need=lack-out[i]; u=min(need,spare[p]); spare[p]-=u; out[i]+=u; need-=u
                n=min(math.ceil(need/per-1e-9),left); left-=n; t=min(per*n,need); out[i]+=t; spare[p]+=per*n-t
        return out,U-left
    if order=='pool':   # a plant burns for the whole of what its reach lacks, then deals it out
        for p in range(len(P)):
            tot=sum(c[0]-out[i] for i,c in enumerate(cs) if p in c[1]); n=min(math.ceil(tot/per-1e-9),left); left-=n; g=per*n
            for i,c in enumerate(cs):
                if p in c[1]: t=min(c[0]-out[i],g); out[i]+=t; g-=t
        return out,U-left
    cnt=collections.Counter(p for c in cs for p in c[1])
    for i,(lack,r,di,own) in enumerate(cs):
        if not r: continue
        need=lack
        for p in (sorted(r,key=lambda p:spare[p]) if order=='listed' else []):
            u=min(need,spare[p]); spare[p]-=u; need-=u
        n=min(math.ceil(need/per-1e-9),left); left-=n; t=min(per*n,need); need-=t; out[i]=lack-need
        b={'first':r[0],'own':own if own in r else min(r,key=lambda p:di[p]),'near':min(r,key=lambda p:di[p]),'most':max(r,key=lambda p:(cnt[p],-p))}[pick]
        spare[b]+=per*n-t
    return out,U-left
V=[('plant',''),('pool',''),('listed','first'),('listed','own'),('listed','near'),('listed','most')]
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
                            at=(d['x'],d['y']); P.append((at,6+mex+(3 if any(a==at and tt<t for tt,a in tes) else 0),c['name']))
        if other or not P: continue
        cs=[];act=[];nm=[];proj=[]
        for c in e['cities']:
            p=c.get('power') or {}
            if p.get('fully_powered_by_active_project'):
                proj.append((c['name'],p.get('required'),p.get('temporary'))); continue
            lack=(p.get('required') or 0)-(p.get('free') or 0)
            if lack<=0: continue
            di=[D(q,(c['x'],c['y'])) for q,_,_ in P]; own=[i for i,x in enumerate(P) if x[2]==c['name']]
            cs.append((lack,[i for i,(q,r,_) in enumerate(P) if di[i]<=r],di,own[0] if own else -1)); act.append(p.get('temporary') or 0); nm.append(c['name'])
        if not cs or not any(act): continue
        shortb=any(c[1] and a<c[0] for c,a in zip(cs,act))
        res={}
        for o,k in V:
            hit=[run(cs,P,U,o,k)[1] for U in range(0,31) if run(cs,P,U,o,k)[0]==act]; res[o+' '+k]=hit[:1]
        out.append((f.split('/')[-2][-17:],t,shortb,res,list(zip(nm,[(c[0],c[1]) for c in cs],act)),proj,(e['strategic_resources'] or {}).get('RESOURCE_COAL'),(e['strategic_resource_income'] or {}).get('RESOURCE_COAL')))
    return out
if __name__=='__main__':
    with Pool(6) as p: R=[r for x in p.map(one,sorted(glob.glob(S+'logs/*/events.jsonl')),chunksize=1) for r in x]
    json.dump(R,open(S+'short3.json','w'))
    sh=[r for r in R if r[2]]; print(len(R),'boards with fuel power,',len(sh),'short')
    for o,k in V: print(f"{o+' '+k:16}",sum(bool(r[3][o+' '+k]) for r in sh))
    print('no projects:',sum(not r[5] for r in sh),{o+' '+k:sum(bool(r[3][o+' '+k]) for r in sh if not r[5]) for o,k in V})
    m=[r for r in sh if not any(r[3].values())]; print('no rule fits',len(m),collections.Counter(r[0] for r in m))
    for r in m[::max(1,len(m)//8)]: print(r[0][-9:],r[1],'coal',r[6],r[7],'proj',r[5],r[4])
    print('--- plant fits, listed most does not'); 
    for r in [r for r in sh if r[3]['plant '] and not r[3]['listed most']][:4]: print(r[0][-9:],r[1],r[4])
    print('--- reverse')
    for r in [r for r in sh if not r[3]['plant '] and r[3]['listed most']][:4]: print(r[0][-9:],r[1],r[4])
