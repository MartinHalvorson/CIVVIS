"""read_free.py BASE ARM... : seats of the two files paired by game and chair; wins by whether the seat is a free one (dealt `civvis` in BASE)."""
import json,sys,math,collections
def rows(p):
    f=open(p); f.readline(); d={}
    for l in f:
        r=json.loads(l)
        if r.get('kind')=='game': d[(r['seed'],r['seat'])]=r
    return d
B=rows(sys.argv[1]+'.jsonl')
for a in sys.argv[2:]:
    A=rows(a+'.jsonl'); ks=[k for k in B if k in A]; games=len({k[0] for k in ks})
    for name,pick in (('free',True),('others',False)):
        by=collections.defaultdict(list); w=[0,0]; v=[collections.Counter(),collections.Counter()]; n=0
        for k in ks:
            if (B[k]['player_target']=='civvis')!=pick: continue
            n+=1; by[k[0]].append(A[k]['win']-B[k]['win']); w[0]+=B[k]['win']; w[1]+=A[k]['win']
            for i,r in enumerate((B[k],A[k])):
                if r['win']: v[i][r['victory']]+=1
        d=[sum(x) for x in by.values()]; m=len(d); s=sum(d); mean=s/m; sd=math.sqrt(sum((x-mean)**2 for x in d)/(m-1)); se=sd*math.sqrt(m)
        print(f"{a:10s} {name:7s} {games} games {n} seats: {100*w[0]/n:.1f}% -> {100*w[1]/n:.1f}%  diff {100*s/n:+.1f} (error {100*se/n:.1f}, z {s/se if se else 0:+.1f})  {dict(v[0])} -> {dict(v[1])}")
