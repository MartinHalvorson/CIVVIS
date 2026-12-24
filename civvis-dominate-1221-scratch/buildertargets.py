import json,collections,glob,sys
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
def hexd(a,b):
    def cu(p):
        x=p[0]-(p[1]-(p[1]&1))//2; z=p[1]; return x,-x-z,z
    A,B=cu(a),cu(b); return max(abs(i-j) for i,j in zip(A,B))
def one(f):
    H=collections.defaultdict(dict); seen=set(); M=collections.defaultdict(dict); X=collections.Counter()
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t)
            for u in e['units']:
                if u['kind']=='UNIT_BUILDER': H[u['id']][t]=((u['x'],u['y']),u.get('build_charges'))
        elif '"kind": "order_verified"' in l and '"MOVE_TO"' in l:
            X['keys '+','.join(sorted(json.loads(l)))]+=1
    segs=[]
    for u,h in H.items():
        path=[]; 
        for a in sorted(h):
            path.append((a,h[a][0],h[a][1]))
            nxt=h.get(a+1)
            if nxt is None: path=[]; continue
            if (h[a][1] or 0)>(nxt[1] or 0):
                # path[0] .. path[-1] ended at job tile nxt[0]
                job=nxt[0]; d=hexd(path[0][1],job); n=len(path); segs.append((n,d,sum(1 for i in range(1,len(path)) if hexd(path[i][1],job)>hexd(path[i-1][1],job)),f.split('/')[-2][11:],u,path[0][0])); path=[]
    return segs,X
if __name__=='__main__':
    R=Pool(8).map(one,sorted(glob.glob(S+'logs/*/events.jsonl')))
    segs=[s for r,_ in R for s in r]; X=collections.Counter()
    for _,x in R: X+=x
    print(X.most_common(3))
    n=len(segs); T=sum(s[0] for s in segs); need=sum(max(1,(s[1]+1)//2 if False else s[1]) for s in segs)
    print('jobs',n,'turns',T,'sum of distance to the job',sum(s[1] for s in segs),'turns moving AWAY from the job',sum(s[2] for s in segs))
    for lo,hi in((1,1),(2,3),(4,6),(7,11),(12,99)):
        q=[s for s in segs if lo<=s[0]<=hi]; print(f'{lo}-{hi} turns: {len(q)} jobs, {sum(s[0] for s in q)} turns, mean distance {sum(s[1] for s in q)/len(q):.1f}, away-steps {sum(s[2] for s in q)}')
    segs.sort(reverse=True); print([s for s in segs[:25]])
