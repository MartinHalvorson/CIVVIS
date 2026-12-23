import sys,json,os,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
R=os.path.expanduser('~/civvis-civ6-runs/control/'); rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
for w,yl in (('LADY_SIX_SKY','science'),('LAUTARO','production'),('NZINGA_MBANDE','gold'),('NZINGA_MBANDE','culture')):
    run=R+rank[w][1]; st=y.load_states(run); ts=[t for t in sorted(st) if t>=40]; ts=ts[::max(1,len(ts)//8)]
    d5=collections.Counter(); d6=collections.Counter()
    for t in ts:
        for B,d in ((S+'civvis_orders-five',d5),(S+'civvis_orders-six',d6)):
            for x in y.city_comparisons(st[t],y.dump_mirror(B,run,t)): d[round(x['delta'].get(yl,0),1)]+=1
    print(w,yl,'\n  before',sorted(d5.items()),'\n  after ',sorted(d6.items()))
