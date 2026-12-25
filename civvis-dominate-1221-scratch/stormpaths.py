# how real storms move: steps a turn, headings, footprint. stormpaths.py
import os,re,collections,hashlib,sys
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; seen=set(); steps=collections.defaultdict(collections.Counter); turnsof=collections.Counter(); head=collections.defaultdict(collections.Counter); jump=collections.Counter(); W={}; foot=collections.defaultdict(collections.Counter); ex=[]
def cube(x,y): q=x-(y-(y&1))//2; return q,y
def dist(a,b,w):
    best=99
    for s in(-w,0,w):
        q1,r1=cube(*a); q2,r2=cube(b[0]+s,b[1]); dq,dr=q1-q2,r1-r2; best=min(best,(abs(dq)+abs(dr)+abs(dq+dr))//2)
    return best
def direction(a,b,w):
    dx=(b[0]-a[0]+w//2)%w-w//2; dy=b[1]-a[1]
    if dy==0: return 'E' if dx>0 else 'W'
    odd=a[1]&1; e=dx==(1 if odd else 0)
    return ('N' if dy>0 else 'S')+('E' if e else 'W')
for g in sorted(os.listdir(G)):
    p=G+g+'/Game_RandomEvents.csv'
    if not os.path.exists(p): continue
    L=[l.strip() for l in open(p,errors='ignore')][1:]; key=hashlib.md5('\n'.join(L[:40]).encode()).hexdigest()
    if key in seen or len(L)<40: continue
    seen.add(key)
    # map width from a storm row (x,y) and the last plot of the path that follows it
    votes=collections.Counter(); rows=[]
    for i,l in enumerate(L):
        m=re.match(r'(\d+), STORM, Severity = (\d), ([^,]+), Center at: \((\d+) - (\d+)\), Tiles Damaged = (\d+), Pop Lost = (\d+), Units Killed = (\d+), Fertility Added = (\d+)',l)
        if m: rows.append([int(m[1]),int(m[2]),m[3],(int(m[4]),int(m[5])),tuple(map(int,m.groups()[5:])),None]); continue
        m=re.match(r'(\d+), STORM MOVEMENT, ([\d,]+)',l)
        if m and rows:
            P=[int(x) for x in m[2].strip(',').split(',') if x]; rows[-1][5]=P; x,y=rows[-1][3]
            if y and (P[-1]-x)%y==0: votes[(P[-1]-x)//y]+=1
    if not votes: continue
    w=votes.most_common(1)[0][0]; W[g]=(w,votes.most_common(3)); active=[]
    for t,sev,name,c,st,P in rows:
        if P is None: active.append([name,t,c,1,[]]); turnsof['born']+=1; continue
        Q=[(p%w,p//w) for p in P]
        cand=[a for a in active if a[0]==name and a[1]==t-1]
        near=[a for a in cand if dist(a[2],Q[0],w)<=1] or cand[:1]
        if near:
            a=near[0]; chain=[a[2]]+Q; a[1],a[2]=t,c; a[3]+=1
            for u,v in zip(chain,chain[1:]):
                d=dist(u,v,w); jump[d]+=1
                if d==1: a[4].append(direction(u,v,w))
        steps[name][len(P)]+=1; ex.append((g,t,name,Q))
    for a in active: turnsof[a[3]]+=1; head[a[0]][tuple(collections.Counter(a[4]).most_common(3))]+=1
print('width votes',W); print('storm turns',turnsof); print('jump lengths',jump)
for k,v in steps.items(): print(k,'steps a turn',sorted(v.items()))
for k,v in head.items(): print(k,[h for h,_ in v.most_common(9)])
