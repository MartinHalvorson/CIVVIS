import json,glob,collections,sys
C=collections.Counter; S='/private/tmp/claude-501/s/925671207554/scratchpad/'
R=json.load(open(S+'grow.json')); g={(r['run'],r['turn'],r['name']):r for r in R}
for dr in sys.argv[1:]:
    h=C(); a=C(); am=C(); hs=C()
    for f in glob.glob(S+dr+'/civvis*.json'):
        run=f.split('/')[-1][:-5]; d=json.load(open(f))
        for n,v in d['housing'].items():
            for t,x in v.items(): h[x==0]+=1
        for n,v in d['amenities'].items():
            for t,x in v.items():
                a[x==0]+=1; r=g.get((run,int(t),n))
                if r and x and not r.get('amenities_war_weariness'): am[r['civ'][13:],x]+=1
        for k,v in d['housing_sources'].items():
            n,s=k.rsplit('/',1)
            for t,x in v.items():
                r=g.get((run,int(t),n))
                if r and x and s not in('improvements','civics','other'): hs[r['civ'][13:],s,x]+=1
    print(dr,'housing same',h[True],'not',h[False],'| amenities same',a[True],'not',a[False]); print(' housing',hs.most_common(14)); print(' amenities',am.most_common(16))
