import json,math,glob,itertools,collections
import short4
from short4 import *
# keep P in the output of short boards
src=open('short4.py').read().replace("[(c[0],c[1],c[3]) for c in cs],act))","cs,act,P,e.get('strategic_resources',{}).get('RESOURCE_COAL'),[(g['type'][13:],g['x'],g['y'],g['established'],[p[19:] for p in g['promotions']]) for g in e['governors']]))").replace("if __name__=='__main__':","if False:")
exec(compile(src,'short4x','exec'),globals())
def deal(cs,P,U,order,per,own=True,stay=False,once=False):
    out=[0.0]*len(cs); left=U; spare_all=0
    for p in order:
        sp=0.0; c=[i for i in range(len(cs)) if p in cs[i][1]]
        if own: c.sort(key=lambda i:cs[i][3]!=p)
        for i in c:
            need=cs[i][0]-out[i]; u=min(need,sp); sp-=u; out[i]+=u; need-=u
            if need<=0: continue
            k=min(math.ceil(need/per[p]-1e-9),left); left-=k; g=k*per[p]
            if once and k: g=k*4+1 if per[p]==5 else k*4
            t=min(g,need); out[i]+=t; sp+=g-t
            if stay and per[p]==5: sp=0
    return out
if __name__=='__main__':
    files=[f for f in sorted(glob.glob(S+'logs/*/events.jsonl')) if '101856Z' in f or '123730Z-cont1' in f]
    R=[r for f in files for r in one(f) if r[0]=='short' and r[4]]
    print(len(R)); T=collections.Counter(); ex=[]
    for r in R:
        cs,act,P=r[5],r[6],r[7]; n=len(P); m=[i for i,p in enumerate(P) if p[3]==5]
        base=[p[3] for p in P]; four=[4]*n; five=[5]*n
        orders={'city':list(range(n)),'magnus first':m+[i for i in range(n) if i not in m],'magnus last':[i for i in range(n) if i not in m]+m}
        for (on,o),(pn,pe),st,on1 in itertools.product(orders.items(),(('his',base),('none',four),('all',five)),(False,True),(False,True)):
            if any(deal(cs,P,U,o,pe,True,st,on1)==act for U in range(31)): T[(on,pn,'no spare' if st else '','+1 once' if on1 else '')]+=1
    for k,v in T.most_common(8): print(v,k)
    for r in R[::max(1,len(R)//9)]: print(r[1],r[2],'magnus plant',[i for i,p in enumerate(r[7]) if p[3]==5],'coal',r[8],[(c[0],c[1],c[3],a) for c,a in zip(r[5],r[6])]); 
    print([g for g in R[0][9]]); print([g for g in R[-1][9]])
