import json,glob,collections,sys
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
IZ=('DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HANSA','DISTRICT_OPPIDUM')
def ax(x,y): return x-(y-(y&1))//2, y
def d1(a,b):
    q1,r1=ax(*a); q2,r2=ax(*b); return (abs(q1-q2)+abs(r1-r2)+abs(q1+r1-q2-r2))//2
def one(f):
    from co2plant import boards
    out=[]; rows={}; W=0
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows.setdefault(e['turn'],e)
    for e in rows.values():
        W=max([W]+[c['x'] for c in e['cities']])
        W=max([W]+[p[0] if isinstance(p,list) else p.get('x',0) for p in (e.get('plots') or []) if isinstance(p,(list,dict))])
    W=e.get('map_width') or (e.get('map') or {}).get('width') or None if rows else None
    def D(a,b):
        return min(d1(a,b),*( [d1((a[0]+W,a[1]),b),d1((a[0]-W,a[1]),b)] if W else [99]))
    for t,e in rows.items():
        P=[]
        for c in e['cities']:
            if any('POWER_PLANT' in b for b in c['buildings']):
                for d in c['districts']:
                    if d['type'] in IZ and d['complete']: P.append(((d['x'],d['y']),(c['x'],c['y']),c['name'],d.get('pillaged')))
        if not P: continue
        for c in e['cities']:
            p=c.get('power') or {}
            if not p.get('required') or p.get('fully_powered_by_active_project'): continue
            at=(c['x'],c['y']); tiles=[at]+[(d['x'],d['y']) for d in c['districts']]
            out.append((f.split('/')[-2][-17:],t,c['name'],p.get('temporary') or 0,p['required'],p.get('free') or 0,
              min(D(i,at) for i,_,_,_ in P),min(D(k,at) for _,k,_,_ in P),min(D(i,x) for i,_,_,_ in P for x in tiles),min(D(k,x) for _,k,_,_ in P for x in tiles),W))
    return out
if __name__=='__main__':
    with Pool(6) as p: R=[r for x in p.map(one,sorted(glob.glob(S+'logs/*/events.jsonl')),chunksize=1) for r in x]
    json.dump(R,open(S+'reach.json','w'))
    print(len(R),'city-turns, widths',collections.Counter(r[-1] for r in R))
    for i,n in ((6,'IZ to centre'),(7,'centre to centre'),(8,'IZ to any district'),(9,'centre to any district')):
        c=collections.defaultdict(lambda:[0,0])
        for r in R: c[r[i]][r[3]>0]+=1
        print(n,{k:tuple(v) for k,v in sorted(c.items()) if k<=14},'(dark, fuelled)')
