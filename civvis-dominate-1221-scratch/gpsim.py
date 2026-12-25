# gpsim.py ERRFILE...: do simulated games draw Great People the way the logged games do?
import sys,json,collections,math
d=json.load(open('/Users/civvis/civvis-leader-tourism-follows-the-host-4cd9/data/great_people.json')); d=d.get('great_people',d)
N=collections.Counter((v['kind'],v['era']) for v in d.values())
G=collections.defaultdict(list); other=0
for f in sys.argv[1:]:
    for l in open(f):
        if not l.startswith('GPDRAW'): continue
        _,seed,turn,kind,who,era,we,n,i=l.split(); seed=int(seed)
        if not 770000<seed<780000: other+=1; continue
        G[seed].append((int(turn),kind,who,int(era),int(we),int(n),int(i)))
print('games',len(G),'draws',sum(map(len,G.values())),'draws on other boards',other)
bad=dup=size=ahead=0; H=collections.defaultdict(collections.Counter); order=collections.defaultdict(list); first=collections.defaultdict(collections.Counter)
for s,L in G.items():
    seen=set(); used=collections.Counter()
    for t,k,w,e,we,n,i in L:
        dup+=w in seen; seen.add(w); left={x:N[k,x]-used[k,x] for x in range(9)}
        want=[x for x in range(we,9) if left[x]>0]
        bad+=not want or want[0]!=e; size+=left[e]!=n; ahead+=e>we; used[k,e]+=1; H[n][i]+=1; order[k,s].append(w)
        if len(order[k,s])==1: first[k][w]+=1
print('wrong era',bad,'| repeated person',dup,'| wrong list length',size,'| from a later era',ahead)
for n in sorted(H):
    if n<2: continue
    c=[H[n][i] for i in range(n)]; ex=sum(c)/n; print(' list of',n,c,'chi2 %.1f on %d'%(sum((x-ex)**2/ex for x in c),n-1))
for k in sorted(first): print(' first',k,len(first[k]),'of',max(N[k,min(e for kk,e in N if kk==k)],0),'seen; distinct orders',len({tuple(v) for (kk,s),v in order.items() if kk==k}),'of',len(G))
print('new in Future era',sum(we==8 for L in G.values() for x in L for we in [x[4]]),'| last era reached',max(x[4] for L in G.values() for x in L))
