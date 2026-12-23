import json,sys,collections,concurrent.futures as cf
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
ST={w:y.load_states(S+'logs/'+rank[w][1]) for w in rank}
def one(a):
    w,t=a
    try: return w,t,y.dump_mirror(sys.argv[1],S+'logs/'+rank[w][1],t)['strategic_income_host_minus_model'],ST[w][t].get('strategic_resource_income'),ST[w][t].get('policies')
    except Exception as e: return w,t,None,None,None
jobs=[]
for w in ST:
    ts=[t for t in sorted(ST[w]) if t>=40]; jobs+=[(w,t) for t in ts[::max(1,len(ts)//5)]]
n=collections.Counter(); off=collections.defaultdict(list)
with cf.ThreadPoolExecutor(5) as ex:
    for w,t,d,h,p in ex.map(one,jobs):
        if not d: continue
        for k,v in d.items():
            inc=h.get('RESOURCE_'+k.upper(),0)
            if inc or v:
                n[(k,'exact' if abs(v)<1e-6 else 'off')]+=1
                if abs(v)>1e-6: off[(w,k)].append((t,inc,round(inc-v,1)))
print(sorted(n.items()))
for k,v in sorted(off.items(),key=lambda kv:-len(kv[1])): print(*k,'(turn,host,ours)',v)
