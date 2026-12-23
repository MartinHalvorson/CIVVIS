import json,sys,collections,concurrent.futures as cf
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
ST={w:y.load_states(S+'logs/'+rank[w][1]) for w in rank}
RATE=dict(coal=3,oil=3,uranium=3,horses=2,iron=2,niter=2,aluminum=2)
d=y.dump_mirror(sys.argv[1],S+'logs/'+rank['TOKUGAWA'][1],166)
print({k:v for k,v in d['plots'][0].items()})
print([p for p in d['plots'] if p.get('resource')=='niter' or 'niter' in json.dumps(p)][:6])
def one(a):
    w,t=a
    try: d=y.dump_mirror(sys.argv[1],S+'logs/'+rank[w][1],t)
    except Exception: return w,t,None,None
    return w,t,d['strategic_income_host_minus_model'],[p for p in d['plots'] if p.get('resource') in RATE]
if len(sys.argv)>2:
    jobs=[]
    for w in ST:
        ts=[t for t in sorted(ST[w]) if t>=40]; jobs+=[(w,t) for t in ts[::max(1,len(ts)//5)]]
    C=collections.Counter(); ex=[]
    with cf.ThreadPoolExecutor(5) as ex_:
        for w,t,dd,P in ex_.map(one,jobs):
            if not dd: continue
            own={(x,yy) for c in ST[w][t]['cities'] for x,yy in [(c['x'],c['y'])]}
            D={(q['x'],q['y']):q['type'] for c in ST[w][t]['cities'] for q in c.get('districts') or [] if q.get('complete')}
            for k,r in RATE.items():
                u=[D[(p['x'],p['y'])] for p in P if p['resource']==k and (p['x'],p['y']) in D and (p['x'],p['y']) not in own]
                v=dd.get(k,0)
                if v or u: C[('sources missing',round(v/r,1),'under districts',len(u))]+=1
                if abs(v-r*len(u))>.01 : ex.append((w,t,k,v,u))
    for k,v in C.most_common(): print(v,*k)
    print(ex[:25])
