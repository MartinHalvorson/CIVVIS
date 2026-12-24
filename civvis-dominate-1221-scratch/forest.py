# forest.py RUNDIR TURN...: share of each cover gone from the five seats' joint view, at the turns named
import json,glob,sys,collections
R=sys.argv[1]; want=[int(x) for x in sys.argv[2:]]
first={}; hist=collections.defaultdict(list); n=0
for p in '12345':
    t=1
    for l in open(glob.glob(R+'/*-p%s/events.jsonl'%p)[0],errors='ignore'):
        if '"kind":"tiles' in l:
            try: e=json.loads(l,strict=False)
            except: continue
            if not isinstance(e.get('plots'),list): continue
            t=e.get('turn',t)
            for k in e['plots']:
                x=(k['x'],k['y']); f=k.get('f') or ''
                hist[x].append((t,f.replace('FEATURE_',''),k.get('im') or '',k.get('dc') or '',k.get('o')))
kinds=collections.Counter()
for x,h in hist.items():
    h.sort(key=lambda v:v[0]); kinds[h[0][1]]+=1
print('tiles seen',len(hist),'first cover',kinds.most_common(24))
WOOD=('FOREST','JUNGLE'); 
def at(h,t):
    c=None
    for v in h:
        if v[0]<=t: c=v
    return c
def isf(f,S): return any(s in f for s in S)
SETS={'woods+rainforest':('FOREST','JUNGLE'),'plus marsh':('FOREST','JUNGLE','MARSH'),'woods only':('FOREST',),'rainforest only':('JUNGLE',)}
for t in want:
    out=[]
    for nm,S in SETS.items():
        o=g=b=0
        for x,h in hist.items():
            if isf(h[0][1],S) and h[0][0]<=t:
                o+=1; c=at(h,t); g+=not isf(c[1],S); b+=('BURN' in c[1])
        o2=sum(1 for x,h in hist.items() if isf(h[0][1],S))
        out.append('%s %d of %d = %.1f%% (all ever seen %d: %.1f%%; burnt or burning %d)'%(nm,g,o,100*g/max(o,1),o2,100*g/max(o2,1),b))
    print('t%d'%t,' | '.join(out))
