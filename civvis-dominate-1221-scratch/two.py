# two.py BASE_BIN NEW_BIN LEADER...: total |model-host| per yield over sampled turns of each leader's logged games
import sys,json,os,collections,concurrent.futures as cf
sys.path.insert(0,'tools'); import civ6_yield_drift as y
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; R=S+'logs/'
base,new=sys.argv[1:3]; rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
who=sys.argv[3:] or list(rank)
def one(a):
    w,t=a; run=R+rank[w][1]; st=ST[w]; out=[]
    for B in (base,new):
        c=collections.Counter()
        try:
            for x in y.city_comparisons(st[t],y.dump_mirror(B,run,t)):
                for k,v in x['delta'].items(): c[k]+=abs(v)
        except Exception as e: return w,t,None
        out.append(c)
    return w,t,out
ST={w:y.load_states(R+rank[w][1]) for w in who}; jobs=[]
for w in who:
    ts=[t for t in sorted(ST[w]) if t>=40]; n=max(1,len(ts)//8); jobs+= [(w,t) for t in ts[::n]]
tot={w:[collections.Counter(),collections.Counter(),0] for w in who}
with cf.ThreadPoolExecutor(5) as ex:
    for w,t,o in ex.map(one,jobs):
        if o: tot[w][0]+=o[0]; tot[w][1]+=o[1]; tot[w][2]+=1
a=b=0
for w,(p,q,n) in tot.items():
    sp,sq=sum(p.values()),sum(q.values()); a+=sp; b+=sq
    if abs(sp-sq)>.5: print(f"{w:22} {n} turns  {sp:7.0f} -> {sq:7.0f}  "+' '.join(f'{k} {p[k]:.0f}->{q[k]:.0f}' for k in p if abs(p[k]-q[k])>.5))
print('ALL',len(who),'leaders',round(a),'->',round(b))
