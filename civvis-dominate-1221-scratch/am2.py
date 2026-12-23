import json,glob,collections,os
C=collections.Counter
g={(r['run'],r['turn'],r['name']):r for r in json.load(open('grow.json'))}
import sys
D=sys.argv[1] if len(sys.argv)>1 else 'drift'
rows=[]; per=collections.defaultdict(list)
for f in sorted(glob.glob(D+'/civvis*.json')):
    run=os.path.basename(f)[:-5]; d=json.load(open(f)); by=collections.defaultdict(dict)
    for c,v in d['amenities'].items():
        for t,x in v.items(): by[int(t)][c]=x
    for t,v in by.items():
        s=sum(v.values()); rs=[g[run,t,c] for c in v if (run,t,c) in g]
        if len(rs)!=len(v): continue
        rows.append((run,t,rs[0]['civ'][13:],len(v),s,v)); per[run,rs[0]['civ'][13:],rs[0]['lead'][7:]].append((t,len(v),s))
print(len(rows),'empire turns; total gap 0 in',sum(r[4]==0 for r in rows))
for k,v in sorted(per.items(),key=lambda z:-sum(abs(x[2]) for x in z[1])):
    if sum(abs(x[2]) for x in v)>6: print(k[0][-16:],k[1],k[2],' '.join(f"t{t}:{n}c{s:+d}" for t,n,s in v if s))
