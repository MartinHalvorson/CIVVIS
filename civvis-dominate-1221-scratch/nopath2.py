import json,glob,collections
from multiprocessing import Pool
def ax(x,y): return x-(y-(y&1))//2, y
def dist(a,b,w):
    best=99
    for dx in (0,-w,w):
        q1,r1=ax(*a); q2,r2=ax(b[0]+dx,b[1]); best=min(best,(abs(q1-q2)+abs(r1-r2)+abs(q1+r1-q2-r2))//2)
    return best
def one(f):
    plots={}; st=None; C=collections.Counter(); D=collections.Counter(); ex=collections.defaultdict(list); seen=set(); W=0; ours={}; run=f.split('/')[-2][-17:]
    for l in open(f,errors='replace'):
        if '"kind": "tiles"' in l:
            e=json.loads(l)
            for k,v in e.items():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: plots[(p['x'],p['y'])]=p; W=max(W,p['x']+1)
            continue
        if '"favor_sources"' in l: st=json.loads(l); continue
        if '"move_no_path"' not in l: continue
        e=json.loads(l)
        if e.get('why')!='move_no_path' or st is None: continue
        s=(e['turn'],e['unit'])
        if s in seen: continue
        seen.add(s); a=tuple(e['at']); b=tuple(e.get('issued_want') or (e['x'],e['y'])); d=dist(a,b,W)
        if d!=1: C['%s tiles away'%('2-3' if d<4 else '4+')]+=1; continue
        p=plots.get(b,{}); here=[u for u in st['units'] if (u['x'],u['y'])==b and u['id']!=e['unit']]
        them=[]
        for key in ('hostiles','rivals','minors'):
            for r in st.get(key) or []:
                if (r.get('x'),r.get('y'))==b: them.append((key,r.get('kind') or 'city'))
                for u in r.get('units') or []:
                    if (u.get('x'),u.get('y'))==b: them.append((key,u.get('kind') or u.get('type')))
        o=p.get('o'); t=str(p.get('t')); water='COAST' in t or 'OCEAN' in t; sea=e['unit_kind'] in('UNIT_GALLEY','UNIT_QUADRIREME','UNIT_CARAVEL','UNIT_FRIGATE','UNIT_IRONCLAD','UNIT_BATTLESHIP','UNIT_DESTROYER','UNIT_SUBMARINE')
        embark=e.get('embarked')
        if them: why='rival or barbarian unit there: '+them[0][0]
        elif here: why='our own unit there'
        elif 'MOUNTAIN' in t: why='mountain'
        elif p.get('f') in('FEATURE_ICE',): why='ice'
        elif o not in (0,None,-1): why='foreign ground owner '+('minor' if o>=6 else 'rival')
        elif water and not sea: why='land unit onto water'
        elif not water and sea: why='ship onto land'
        elif not p: why='tile never seen'
        else: why='open ground'
        C[why]+=1; D[(why,e['unit_kind'])]+=1
        if len(ex[why])<3: ex[why].append((run,e['turn'],e['unit_kind'],'moves',e['moves'],a,'->',b,{k:p.get(k) for k in('t','f','o','d','i','ri','cl','h','im')},[u['kind'] for u in here]))
    return C,D,dict(ex)
if __name__=='__main__':
    C=collections.Counter(); D=collections.Counter(); X=collections.defaultdict(list)
    with Pool(6) as p:
        for c,d,x in p.imap_unordered(one,sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl'))):
            C+=c; D+=d
            for k,v in x.items(): X[k]+=v
    for k,n in C.most_common(): print(n,k,[(u[5:],m) for (w,u),m in D.most_common(200) if w==k][:6])
    for k in X:
        for x in X[k][:3]: print(k,'|',*x)
