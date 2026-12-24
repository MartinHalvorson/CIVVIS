import json,glob,collections
from multiprocessing import Pool
def one(d):
    C=collections.Counter(); ex=[]
    try: D=[json.loads(l) for l in open(d+'/decisions.jsonl')]
    except Exception: return C,ex
    P={}
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); P[(e['turn'],e.get('frame') or 0)]={u['id']:((u['x'],u['y']),u['kind']) for u in e['units']}
    for e in D:
        t=e.get('turn') or e['decision'].get('turn'); fr=e['decision'].get('frame') or 0; pos=P.get((t,fr))
        if not pos: continue
        C['decisions']+=1; first={}; last={}
        for o in e.get('orders') or []:
            if o.get('kind')=='unit' and o.get('verb')=='MOVE_TO': first.setdefault(o['subject'],(o['x'],o['y'])); last[o['subject']]=(o['x'],o['y'])
        at={v[0]:k for k,v in pos.items()}
        for u,b in first.items():
            if u not in pos: continue
            a=pos[u][0]
            for v,(q,k) in pos.items():
                if v!=u and q==b and first.get(v)==a and u<v: C['two units ordered onto each other']+=1; ex.append((d[-17:],t,fr,pos[u][1],a,k,b))
    return C,ex
if __name__=='__main__':
    C=collections.Counter(); X=[]
    with Pool(6) as p:
        for c,x in p.imap_unordered(one,sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*'))): C+=c; X+=x
    print(C); print(collections.Counter((a[3][5:],a[5][5:]) for a in X).most_common(10)); [print(*x) for x in X[:8]]
