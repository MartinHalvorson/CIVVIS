import json,glob,collections
from multiprocessing import Pool
def one(f):
    C=collections.Counter(); K=collections.Counter(); ex=[]; ref={}; moved=collections.defaultdict(list); pos={}; st=None; run=f.split('/')[-2]
    acted=set(); lines=[]
    def close(t):
        for (tt,u),e in list(ref.items()):
            if tt!=t: continue
            b=tuple(e.get('issued_want') or (e['x'],e['y'])); a=tuple(e['at']); ms=moved.get((t,u),[])
            occ=[x for x in e['_units'] if (x['x'],x['y'])==b and x['id']!=u]
            if not occ: del ref[(tt,u)]; continue
            r='reached the tile later that turn' if b in ms else 'moved somewhere else' if ms else 'never moved'
            combat=lambda k: not any(w in k for w in('BUILDER','SETTLER','GREAT_','MISSIONARY','APOSTLE','TRADER','GURU','SPY','INQUISITOR','ARCHAEO','NATURALIST','ROCK'))
            blk=[x for x in occ if combat(x['kind'])==combat(e['unit_kind'])] or occ
            o=blk[0]; om=moved.get((t,o['id']),[])
            C[(r,'blocker left' if om else 'blocker stayed')]+=1
            if r=='never moved': K[(e['unit_kind'][5:],o['kind'][5:],'left' if om else 'stayed')]+=1
            if r=='never moved' and len(ex)<2: ex.append((run,t,u,e['unit_kind'],a,b,o['id'],o['kind']))
            del ref[(tt,u)]
    cur=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            st=json.loads(l)
            if st['turn']!=cur:
                if cur is not None: close(cur)
                cur=st['turn']
        elif '"host_move"' in l and '"state_change": false' in l:
            e=json.loads(l); moved[(e['turn'],e['unit'])].append((e['x'],e['y']))
        elif '"move_no_path"' in l and st is not None:
            e=json.loads(l)
            if e.get('why')=='move_no_path' and (e['turn'],e['unit']) not in ref: e['_units']=st['units']; ref[(e['turn'],e['unit'])]=e
    if cur is not None: close(cur)
    return C,K,ex
if __name__=='__main__':
    C=collections.Counter(); K=collections.Counter(); X=[]
    with Pool(6) as p:
        for c,k,x in p.imap_unordered(one,sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl'))): C+=c; K+=k; X+=x
    [print(n,*k) for k,n in C.most_common()]; print(K.most_common(14)); [print(*x) for x in X[:8]]
