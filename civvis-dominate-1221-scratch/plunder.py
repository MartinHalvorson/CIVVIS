import json,glob,collections
from five import states
def dist(a,b,W):
    def cube(x,y): q=x-(y-(y&1))//2; return q,y
    best=99
    for s in(-W,0,W):
        q1,r1=cube(*a); q2,r2=cube(b[0]+s,b[1]); dq,dr=q1-q2,r1-r2
        best=min(best,max(abs(dq),abs(dr),abs(dq+dr)))
    return best
tot=collections.Counter(); per=[]; ex=[]
for f in sorted(glob.glob('logs/*Z')):
    g=f.split('T')[-1][:-1]; seen=set(); close=set(); on=set(); war=0; last=0
    try: S=list(states(g))
    except Exception: continue
    for e in S:
        last=e['turn']; mil=[(u['x'],u['y'],u.get('max_moves') or 2,u.get('type') or u.get('kind')) for u in e.get('units') or [] if (u.get('combat') or 0)>0 and u.get('x',-1)>=0]
        w=[r for r in e['rivals'] if r.get('at_war')]; war+=bool(w)
        for r in w:
            for u in r.get('units') or []:
                if u.get('kind')!='UNIT_TRADER': continue
                seen.add((r['player'],u['id'])); 
                ds=[(dist((u['x'],u['y']),(m[0],m[1]),84),m) for m in mil]
                if not ds: continue
                d,m=min(ds)
                if d<=1: on.add((r['player'],u['id']))
                if d<=2: close.add((r['player'],u['id'])); 
                if d<=1 and len(ex)<8: ex.append((g,e['turn'],r.get('leader'),(u['x'],u['y']),d,m))
    per.append((g,last,war,len(seen),len(close),len(on)))
print('games',len(per),'with war',sum(1 for p in per if p[2]),'war turns',sum(p[2] for p in per))
print('enemy Traders seen',sum(p[3] for p in per),'within 2 tiles of a soldier',sum(p[4] for p in per),'within 1',sum(p[5] for p in per))
print('games with one within 2:',sum(1 for p in per if p[4])); print(sorted(per,key=lambda p:-p[4])[:10]); [print(x) for x in ex]
