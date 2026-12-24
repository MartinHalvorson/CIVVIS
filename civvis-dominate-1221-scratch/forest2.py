# forest2.py RUNDIR T...: ways of counting lost forest, at the turns named
import json,glob,sys,collections
R=sys.argv[1]; want=[int(x) for x in sys.argv[2:]]
hist=collections.defaultdict(list)
for p in '12345':
    t=1
    for l in open(glob.glob(R+'/*-p%s/events.jsonl'%p)[0],errors='ignore'):
        if '"kind":"tiles' in l:
            try: e=json.loads(l,strict=False)
            except: continue
            if not isinstance(e.get('plots'),list): continue
            t=e.get('turn',t)
            for k in e['plots']:
                hist[(k['x'],k['y'])].append((t,(k.get('f') or '').replace('FEATURE_',''),k.get('im') or '',k.get('dc') or '',k.get('o')))
for h in hist.values(): h.sort(key=lambda v:v[0])
cov=lambda f:'FOREST' in f or 'JUNGLE' in f
clean=lambda f:f in('FOREST','JUNGLE')
trans=collections.Counter(); late=collections.Counter()
for x,h in hist.items():
    late[h[0][0]//10*10]+=1
    for a,b in zip(h,h[1:]):
        if a[1]!=b[1] and (cov(a[1]) or cov(b[1])): trans[(a[1],b[1],'improved' if b[2] else 'district' if b[3] else 'bare')]+=1
print('first sight by turn',sorted(late.items())); print(trans.most_common(16))
for T in want:
    O=G=Gc=E=N=0; imp=0; owned=0; ownedgone=0
    for x,h in hist.items():
        f0=h[0][1]; c=[v for v in h if v[0]<=T]
        if not c: 
            O+=cov(f0); continue
        cur=c[-1]
        if cov(f0): O+=1; G+=not cov(cur[1]); Gc+=not clean(cur[1])
        else: N+=cov(cur[1])
        E+=sum(1 for a,b in zip(c,c[1:]) if clean(a[1]) and not clean(b[1]))
        if cov(cur[1]) and cur[2]: imp+=1
    now=O-G+N
    print('t%d original %d gone %d (%.1f%%) not clean %d (%.1f%%) removals ever %d (%.1f%%) new woods %d improved woods %d (gone+improved %.1f%%) net %.1f%%'%(T,O,G,100*G/O,Gc,100*Gc/O,E,100*E/O,N,imp,100*(G+imp)/O,100*(O-now)/O))
