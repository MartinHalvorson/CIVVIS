import json,collections,glob
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
def cube(x,y): q=x-(y-(y&1))//2; return q,-q-y,y
def d(a,b,w):
    best=99
    for s in(-w,0,w):
        A,B=cube(*a),cube(b[0]+s,b[1]); best=min(best,max(abs(i-j) for i,j in zip(A,B)))
    return best
def one(f):
    seen=set(); prev={}; pt=None; L=[]; K=collections.Counter(); near=collections.Counter(); W=74; bt=0; ph=[]
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t); cur={u['id']:((u['x'],u['y']),u['build_charges']) for u in e['units'] if u['kind']=='UNIT_BUILDER'}
            hs=[(h.get('kind') or h.get('type') or h.get('unit') or '?',h.get('owner'),(h['x'],h['y']),h.get('moves')) for h in e['hostiles'] if 'x' in h]
            if pt==t-1:
                for u,(p,c) in prev.items():
                    if u not in cur and c and c>1:
                        n=sorted((d(p,h[2],W),h[0],h[1]) for h in ph)[:2]; L.append((t,p,c,n))
            for u,(p,c) in cur.items():
                bt+=1; n=[h for h in hs if d(p,h[2],W)<=4]
                for k in {(h[0],h[1]) for h in n}: near[k]+=1
            prev=cur; pt=t; ph=hs
    return f.split('/')[-2][11:],bt,L,near
if __name__=='__main__':
    Q=Pool(6).map(one,sorted(glob.glob(S+'logs/*/events.jsonl')))
    L=[(r,*x) for r,_,l,_ in Q for x in l]; print(sum(q[1] for q in Q),'builder-turns,',len(L),'vanished with 2+ charges'); 
    print('nearest hostile distance the turn before',collections.Counter(x[4][0][0] if x[4] else 'none' for x in L).most_common()); print('kinds within 3',collections.Counter(x[4][0][1] for x in L if x[4] and x[4][0][0]<=3).most_common(15))
    N=collections.Counter()
    for q in Q: N+=q[3]
    print('builder-turns with this hostile within 4:',N.most_common(25))
