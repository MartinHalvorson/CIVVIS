import magnus
from magnus import *
def host(cs,P,U,bonus_city):
    out=[0.0]*len(cs); left=U; burnt=0
    for p in range(len(P)):
        sp=0.0; c=sorted((i for i in range(len(cs)) if p in cs[i][1]),key=lambda i:cs[i][3]!=p)
        for i in c:
            per=5 if i==bonus_city else 4
            need=cs[i][0]-out[i]; u=min(need,sp); sp-=u; out[i]+=u; need-=u
            if need<=0: continue
            k=min(math.ceil(need/per-1e-9),left); left-=k; g=k*per; t=min(g,need); out[i]+=t; sp+=g-t
    return out,U-left
def go(f):
    o=[]
    for r in one(f):
        if r[0]=='short':
            cs,act,P=r[5],r[6],r[7]; m=[i for i,p in enumerate(P) if p[3]==5]
            # Magnus's city, by its own plant
            mc=next((i for i,c in enumerate(cs) if c[3] in m),None) if m else None
            u=[U for U in range(31) if host(cs,P,U,mc)[0]==act]
            o.append((r[1],r[2],bool(m),bool(u),[(c[0],c[1],c[3],a) for c,a in zip(cs,act)],r[8]))
    return o
if __name__=='__main__':
    with Pool(6) as p: R=[r for x in p.map(go,sorted(glob.glob(S+'logs/*/events.jsonl')),chunksize=1) for r in x]
    print('all',sum(r[3] for r in R),'of',len(R),'| Magnus',sum(r[3] for r in R if r[2]),'of',sum(r[2] for r in R))
    for r in R:
        if not r[3]: print(r)
