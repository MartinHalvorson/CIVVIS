# "Pillage Improvement Chance" rolls in a turn whose only disaster is one storm, against the tiles that storm covered
import re,os,collections
src=open('strikeonce.py').read().split("tot=collections.Counter()")[0]; exec(src)
rows=[]
for g in sorted(os.listdir(G)):
    L=[l.strip() for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore')]; v=collections.Counter()
    pr=collections.Counter(); order=collections.defaultdict(list)
    for l in open('/private/tmp/claude-501/s/585736061122/scratchpad/games/'+g+'/RandCalls.csv',errors='ignore'):
        c=l.strip().split(', ')
        if c[0].isdigit() and 'Pillage Improvement Chance' in l: pr[int(c[0])]+=1
    for a,b in zip(L,L[1:]):
        m=re.search(r'STORM, Severity.*Center at: \((\d+) - (\d+)\)',a); k=re.match(r'\d+, STORM MOVEMENT, ([\d,]+)',b)
        if m and k:
            P=[int(i) for i in k[1].strip(',').split(',')]; x,y=int(m[1]),int(m[2])
            if y and (P[-1]-x)%y==0: v[(P[-1]-x)//y]+=1
    if not v or not pr: continue
    W=v.most_common(1)[0][0]; ev=collections.defaultdict(list); st=[]
    for i,l in enumerate(L):
        m=re.match(r'(\d+), (STORM|FLOOD|ERUPTION|DROUGHT|ONEOFF|FLOOD MITIGATED|COASTAL LOWLAND), ',l)
        if m: ev[int(m[1])].append(m[2])
        m=re.match(r'(\d+), STORM, Severity = (\d), ([^,]+), Center at: \((\d+) - (\d+)\)',l)
        if m:
            q=re.match(r'\d+, STORM MOVEMENT, ([\d,]+)',L[i+1] if i+1<len(L) else ''); name='Dust' if 'Dust' in m[3] else [n for n in ('Hurricane','Blizzard','Tornado') if n in m[3]][0]
            P=[int(j) for j in q[1].strip(',').split(',')] if q else [int(m[4])+int(m[5])*W]; st.append((int(m[1]),name,int(m[2]),P,bool(q)))
    life={}
    for T,name,sev,P,moved in st:
        old=set().union(*[c for (t0,c) in life.get((name,sev),[]) if T-3<t0<T] or [set()]) if moved else set()
        cov=set(); al=0
        for c in P: F=foot(c,HEX[name,sev],W); al+=len(F); cov|=F
        life.setdefault((name,sev),[]).append((T,cov))
        if ev[T]==['STORM']: rows.append((g,T,name,sev,len(P),pr[T],al,len(cov),len(cov-old)))
print(len(rows),'storm-only turns'); 
for r in rows[:26]: print(r)
for i,n in ((6,'every step'),(7,'once a turn'),(8,'once in its life')): print(n,'sum',sum(r[i] for r in rows),'rolls',sum(r[5] for r in rows),'equal',sum(r[5]==r[i] for r in rows),'over',sum(r[5]>r[i] for r in rows))
print('---- tiles struck = rolls / damage rows of the event')
ROWS={('Hurricane',1):5,('Hurricane',2):8,('Blizzard',1):4,('Blizzard',2):8,('Dust',1):4,('Dust',2):8,('Tornado',2):8,('Tornado',1):4}
fit=collections.Counter(); odd=[]
for g in sorted(os.listdir(G)):
    try: L=[l.strip() for l in open(G+g+'/Game_RandomEvents.csv',errors='ignore')]
    except OSError: continue
    v=collections.Counter(); ev=collections.defaultdict(list); st=[]
    pr=collections.Counter(int(l.split(', ')[0]) for l in open('/private/tmp/claude-501/s/585736061122/scratchpad/games/'+g+'/RandCalls.csv',errors='ignore') if 'Pillage Improvement Chance' in l)
    for i,l in enumerate(L):
        m=re.match(r'(\d+), (STORM|FLOOD|ERUPTION|DROUGHT|ONEOFF|FLOOD MITIGATED|COASTAL LOWLAND), ',l)
        if m: ev[int(m[1])].append(m[2])
        m=re.match(r'(\d+), STORM, Severity = (\d), ([^,]+), Center at: \((\d+) - (\d+)\)',l)
        if m:
            q=re.match(r'\d+, STORM MOVEMENT, ([\d,]+)',L[i+1] if i+1<len(L) else ''); name='Dust' if 'Dust' in m[3] else [n for n in ('Hurricane','Blizzard','Tornado') if n in m[3]][0]
            P=[int(j) for j in q[1].strip(',').split(',')] if q else None; x,y=int(m[4]),int(m[5]); st.append((int(m[1]),name,int(m[2]),P,(x,y)))
            if P and y and (P[-1]-x)%y==0: v[(P[-1]-x)//y]+=1
    if not v: continue
    W=v.most_common(1)[0][0]; life=collections.defaultdict(list)
    for T,name,sev,P,(x,y) in st:
        n=HEX[name,sev]
        if P is None: life[name,sev].append([T,foot(x+y*W,n,W),set(),x+y*W]); turn=1; cov=foot(x+y*W,n,W); alts={'birth':len(cov)}
        else:
            s=[a for a in life[name,sev] if 0<T-a[0]<3 and (P[0] in nb(a[3],W) or True)]
            if not s: continue
            s=min(s,key=lambda a:0 if P[0] in nb(a[3],W) else 1); turn=T-s[0]+1; cov=set().union(*[foot(c,n,W) for c in P])
            alts={'covered this turn':len(cov),'less the birth tiles':len(cov-s[1]),'less the moving tiles':len(cov-s[2]),'less both':len(cov-s[1]-s[2])}; s[2]|=cov; s[3]=P[-1]
        if ev[T]!=['STORM']: continue
        r=pr[T]/ROWS[name,sev]; fit['turn %d'%turn]+=1
        for k,a in alts.items(): fit['turn %d %s'%(turn,k)]+=a==r
        if not (alts.get('birth')==r or alts.get('less the moving tiles')==r): odd.append((g,T,name,sev,'turn',turn,r,alts))
for k,a in sorted(fit.items()): print(k,a)
for o in odd[:12]: print(o)
