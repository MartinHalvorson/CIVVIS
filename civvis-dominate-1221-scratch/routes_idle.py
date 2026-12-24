import json,glob,collections
from multiprocessing import Pool
def one(f):
    last={}; C=collections.Counter(); M=collections.Counter(); run=f.split('/')[-2]; spans=[]
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); last[e['turn']]=e
    cur=None
    for t,e in sorted(last.items()):
        cap=e.get('trade_capacity') or 0; r=len(e.get('trade_routes') or []); tr=[u for u in e['units'] if u['kind']=='UNIT_TRADER']; free=cap-r
        ph='t1-40' if t<=40 else 't41-80' if t<=80 else 't81-120' if t<=120 else 't121+'
        C[(ph,'capacity')]+=cap
        if free>0:
            idle=max(0,len(tr)-r); C[(ph,'free')]+=free; C[(ph,'Trader exists, not on a route')]+=min(free,idle); miss=free-min(free,idle)
            making=sum(c.get('producing')=='UNIT_TRADER' for c in e['cities']); C[(ph,'Trader being built')]+=min(miss,making); C[(ph,'nobody building one')]+=max(0,miss-making)
            if miss-making>0:
                for c in e['cities']: M[(ph,str(c.get('producing')).split('_')[0]+'_'+'_'.join(str(c.get('producing')).split('_')[1:3]))]+=1
                if cur is None: cur=t
                continue
        if cur is not None: spans.append((run[-17:],cur,t-cur)); cur=None
    return C,M,spans
if __name__=='__main__':
    C=collections.Counter(); M=collections.Counter(); X=[]
    with Pool(6) as p:
        for c,m,x in p.imap_unordered(one,sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl'))): C+=c; M+=m; X+=x
    for ph in('t1-40','t41-80','t81-120','t121+'): print(ph,{k:C[(ph,k)] for k in('capacity','free','Trader exists, not on a route','Trader being built','nobody building one')})
    for ph in('t1-40','t41-80','t81-120'): print(ph,'cities were making',[(k,n) for (p,k),n in M.most_common(80) if p==ph][:9])
    n=[s for _,_,s in X]; n.sort(); print('gaps',len(n),'median length',n[len(n)//2],'10+ turns',sum(s>=10 for s in n)); print(sorted(X,key=lambda x:-x[2])[:12])
