import json,glob,collections
from multiprocessing import Pool
def one(f):
    C=collections.Counter(); G=set(); K=collections.Counter(); seen=set(); ex={}
    for l in open(f,errors='replace'):
        if 'refused' not in l and 'missed' not in l and 'failed' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        k=e.get('kind')
        if k in('orders','state','tiles'): continue
        v=str(e.get('verb') or e.get('op') or e.get('operation') or e.get('want') or e.get('item') or '')[:34]; w=str(e.get('why') or e.get('reason') or '')[:46]
        key=(k,v,w); s=(key,e.get('turn'),e.get('unit') or e.get('subject') or e.get('city'))
        if s in seen: continue
        seen.add(s); C[key]+=1; ex.setdefault(key,l[:300])
    return f,C,ex
if __name__=='__main__':
    T=collections.Counter(); G=collections.Counter(); EX={}
    with Pool(6) as p:
        for f,C,ex in p.imap_unordered(one,sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl'))):
            T+=C
            for k in C: G[k]+=1; EX.setdefault(k,ex[k])
    for k,n in T.most_common(45): print(n,G[k],*k,sep=' | ')
    json.dump([[*k,n,G[k],EX[k]] for k,n in T.most_common(300)],open('/Users/civvis/civvis-dominate-1221-scratch/refusals.json','w'))
