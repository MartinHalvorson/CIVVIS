import json,glob,collections,statistics as st
import sys; S='/private/tmp/claude-501/s/925671207554/scratchpad/'+sys.argv[1]+'/'
fs=[f for f in sorted(glob.glob(S+'civvis*.json'))]
agg=collections.defaultdict(list); worst=collections.defaultdict(list); base=collections.defaultdict(list)
for f in fs:
    d=json.load(open(f)); r=f.split('/')[-1][:-5]
    for k,v in d['subsystems'].items():
        if v.get('n'):
            agg[k].append((v['mae'],v['n'],v['median'],r))
            for w in v['worst']: worst[k].append((w['abs'],r[-20:],w['turn'],w['key'],w['live'],w['sim'])); base[k].append(abs(w['live']))
for k,v in sorted(agg.items()):
    n=sum(x[1] for x in v); m=sum(x[0]*x[1] for x in v)/n
    print(f"{k:20} n={n:6} mean error {m:.3f}  middle game {st.median(x[0] for x in v):.3f}  middle median {st.median(x[2] for x in v):.3f}")
    for w in sorted(worst[k],reverse=True)[:4]: print('     ',[round(x,1) if isinstance(x,float) else x for x in w])
