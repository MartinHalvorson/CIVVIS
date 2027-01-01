import gzip,json,os,collections,statistics as st
from concurrent.futures import ProcessPoolExecutor
S=os.path.dirname(os.path.abspath(__file__))
R={x['tag']:x for x in json.load(open(S+'/huts.json'))}
def one(tag):
    x=R[tag]; huts={(h[0],h[1]):[h[2],h[3]] for h in x['huts']}
    took={}; near={}; cities=[]; terr={}
    units={}; dist={}
    W=74
    def d(a,b):
        def ax(p):
            q=p[0]-(p[1]-(p[1]&1))//2; return q,p[1]
        best=99
        for s in (-W,0,W):
            q1,r1=ax(a); q2,r2=ax((b[0]+s,b[1]))
            dq=q1-q2; dr=r1-r2; best=min(best,max(abs(dq),abs(dr),abs(dq+dr)))
        return best
    with gzip.open(f'{S}/games/{tag}.gz','rt') as fh:
        for l in fh:
            if '"kind": "host_move"' in l:
                e=json.loads(l); k=(e.get('x'),e.get('y'))
                if k in huts and k not in took: took[k]=e['turn']
            elif '"kind": "state"' in l:
                e=json.loads(l); t=e['turn']
                if e.get('frame',0)!=0: continue
                for h,(a,g) in huts.items():
                    if a<=t and (g is None or t<g):
                        for u in e['units']:
                            if u.get('combat',0)>0 or u['kind']=='UNIT_SCOUT':
                                D=d(h,(u['x'],u['y']))
                                if D<near.get(h,(99,))[0]: near[h]=(D,t,u['kind'],u.get('embarked'))
                        for c in e['cities']:
                            D=d(h,(c['x'],c['y'])); dist[h]=min(D,dist.get(h,99))
    return [(tag,h,a,g,took.get(h),near.get(h),dist.get(h)) for h,(a,g) in huts.items()]
if __name__=='__main__':
    with ProcessPoolExecutor(6) as ex: rows=[y for z in ex.map(one,list(R)) for y in z]
    json.dump(rows,open(S+'/late.json','w'))
    n=len(R)
    for lo,hi in ((0,20),(21,40),(41,60),(61,100),(101,300)):
        q=[r for r in rows if lo<=r[2]<=hi]
        tk=[r for r in q if r[4]]
        stand=[ (r[3] or 250)-r[2] for r in q if not r[4]]
        print(f'first seen t{lo}-{hi}: per game {len(q)/n:.2f}; we walked onto {len(tk)/n:.2f}; not taken, stood in our knowledge median {st.median(stand) if stand else 0} turns; not taken with own military/scout ever within 4: {sum(1 for r in q if not r[4] and r[5] and r[5][0]<=4)/n:.2f}; within 8 of our city: {sum(1 for r in q if not r[4] and (r[6] or 99)<=8)/n:.2f}')
