# direction of each storm step against latitude and against the "Storm Direction" roll
import os,re,collections
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; W=74; DN=['E','NE','NW','W','SW','SE']
def direction(a,b):
    dx=(b[0]-a[0]+W//2)%W-W//2; dy=b[1]-a[1]
    if dy==0 and abs(dx)==1: return 0 if dx>0 else 3
    if abs(dy)!=1: return None
    odd=a[1]&1; e=(dx==(1 if odd else 0)); w=(dx==(0 if odd else -1))
    if not(e or w): return None
    return (1 if e else 2) if dy>0 else (5 if e else 4)
lat=collections.defaultdict(collections.Counter); roll=collections.defaultdict(collections.Counter); turn=collections.Counter(); same=collections.Counter()
labels=collections.Counter(); bylat=collections.defaultdict(collections.Counter)
for g in ('all1','races1','races2','split6b','std1','war1','ally1'):
    rolls=collections.defaultdict(list)
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and 'Storm' in c[5]: labels[(c[5],c[1] if 'Direction' in c[5] else '')]+=1
        if len(c)>5 and c[5].startswith('Storm Direction'): rolls[int(c[0])].append(int(c[2]))
    P={}; cen={}; paths=collections.defaultdict(list)
    for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore'):
        m=re.match(r'(\d+), STORM, Severity = (\d), ([^,]+), Center at: \((\d+) - (\d+)\)',l)
        if m: last=(m[3],int(m[1]),(int(m[4]),int(m[5])))
        if m: cen.setdefault((m[3],int(m[1])),[]).append((int(m[4]),int(m[5])))
        m=re.match(r'(\d+), STORM MOVEMENT, ([\d,]+)',l)
        if m: paths[int(m[1])].append((last[0],[(int(p)%W,int(p)//W) for p in m[2].strip(',').split(',') if p]))
    for t in sorted(paths):
        steps=[]
        for name,Q in paths[t]:
            prev=[c for c in cen.get((name,t-1),[]) if direction(c,Q[0]) is not None]
            chain=([prev[0]] if prev else [])+Q; d=[direction(a,b) for a,b in zip(chain,chain[1:])]
            for (x,y),k in zip(chain,d):
                if k is not None: lat[name.split()[-1] if 'Cat' not in name else 'Hurricane'][k]+=1; bylat[y//3*3][DN[k]]+=1
            for a,b in zip(d,d[1:]):
                if a is not None and b is not None: turn[(b-a+3)%6-3]+=1
            steps.append((name,d,bool(prev)))
        if len(steps)==1 and steps[0][2]:
            r=rolls.get(t,[]); d=steps[0][1]
            if len(r)==len(d):
                for v,k,(x,y) in zip(r,d,[c for c in [None]+paths[t][0][1]][:len(d)] if False else [(0,paths[t][0][1][0][1])]*len(d)): roll[(v,'y%02d'%(y//8*8))][DN[k] if k is not None else '?']+=1
            else: same[(len(r),len(d))]+=1
print('labels',labels.most_common(12)); print('turns between steps',sorted(turn.items()))
for y in sorted(bylat): print('y %d-%d'%(y,y+2),dict(bylat[y].most_common()))
for k in sorted(roll,key=lambda z:(z[1],z[0])): print(k,dict(roll[k].most_common()))
print('mismatch rolls v steps',same.most_common(6))
print('--- by row, and where the roll has range 10')
row=collections.defaultdict(collections.Counter)
for g in ('all1','races1','races2','split6b','std1','war1','ally1','lock136','split6'):
    P=G+g+'/Game_RandomEvents.csv'
    if g=='split6' or not os.path.exists(P): continue
    cen=collections.defaultdict(list); last=None; rr=collections.defaultdict(list)
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5 and c[5].startswith('Storm Direction Roll') or (len(c)>5 and c[5]=='Storm Direction'): rr[int(c[0])].append((int(c[1]),int(c[2])))
    for l in open(P,errors='ignore'):
        m=re.match(r'(\d+), STORM, Severity = (\d), ([^,]+), Center at: \((\d+) - (\d+)\)',l)
        if m: last=(m[3],int(m[1])); cen[last].append((int(m[4]),int(m[5])))
        m=re.match(r'(\d+), STORM MOVEMENT, ([\d,]+)',l)
        if m:
            Q=[(int(p)%W,int(p)//W) for p in m[2].strip(',').split(',') if p]; t=int(m[1])
            pv=[c for c in cen.get((last[0],t-1),[]) if direction(c,Q[0]) is not None]; ch=(pv[:1])+Q
            for a,b in zip(ch,ch[1:]):
                k=direction(a,b)
                if k is not None: row[a[1]][DN[k]]+=1
            n=len(rr[t])
            if pv and n==len(Q)+2 and any(x[0]!=5 for x in rr[t]): print('  ',g,t,last[0],'rows',[q[1] for q in ch],'rolls',rr[t],[DN[direction(a,b)] if direction(a,b) is not None else '?' for a,b in zip(ch,ch[1:])])
for y in sorted(row): print(y,'west %d east %d'%(sum(row[y][k] for k in('W','NW','SW')),sum(row[y][k] for k in('E','NE','SE'))),dict(row[y]))
print('=== the rule: latitude = 180*(y+.5)/46-90 or edges to edges; belts at 30 and 60')
for nm,f in (('rows centred',lambda y:180*(y+.5)/46-90),('first row at the pole',lambda y:180*y/45-90)):
    good=bad=0; w=collections.Counter(); mixed=collections.Counter()
    for y in row:
        la=f(y); b=abs(la); east=30<=b<60; st='E' if east else 'W'; no,so=('NE','SE') if east else ('NW','SW')
        lean,oth=(no,so) if (la>=0)==(b<60) else (so,no)
        for k,n in row[y].items():
            if k in(st,lean,oth): good+=n; w['straight' if k==st else 'leaning' if k==lean else 'other']+=n
            else: bad+=n; mixed[y]+=n
    print(nm,'with the belt',good,'against',bad,dict(mixed),dict(w))
