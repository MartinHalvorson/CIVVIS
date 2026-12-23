import json,glob,collections,sys
C=collections.Counter; S='/private/tmp/claude-501/s/925671207554/scratchpad/'; dr=sys.argv[1]
R=json.load(open(S+'grow.json')); by=collections.defaultdict(list)
for r in R: by[r['run'],r['turn']].append(r)
rows=[]
for f in glob.glob(S+dr+'/civvis*.json'):
    run=f.split('/')[-1][:-5]; d=json.load(open(f)); T=collections.defaultdict(dict)
    for n,v in d['amenities'].items():
        for t,x in v.items(): T[int(t)][n]=x
    for t,v in T.items():
        rs=by.get((run,t),[])
        if not rs or len(v)!=len(rs) or any(r.get('amenities_war_weariness') or r.get('amenities_bankruptcy') for r in rs): continue
        rows.append((run,t,sum(v.values()),v,rs))
print(len(rows),'empire turns at peace; net gap',sorted(C(max(-6,min(6,int(r[2]))) for r in rows).items()))
# which features go with a net gap: mean net gap with and without
feat=collections.defaultdict(list)
for run,t,net,v,rs in rows:
    fs={'pol:'+p[7:] for p in rs[0]['pol'] or []}|{'gov:'+str(rs[0]['gov'])[11:],'civ:'+rs[0]['civ'][13:],'golden:'+str(bool(rs[0]['golden']))}
    for r in rs:
        fs|={'b:'+b[9:] for b in r['buildings']}|{'d:'+q[0][9:] for q in r['dist']}|{'src:'+k[10:] for k in r if k.startswith('amenities_') and k not in('amenities_needed','amenities_luxuries') and r[k]}
    for x in fs: feat[x].append((net,run))
m=sum(r[2] for r in rows)/len(rows); print('mean',round(m,2))
out=[(sum(a for a,_ in v)/len(v)-m,len(v),len({q for _,q in v}),k) for k,v in feat.items() if len(v)>=12 and len({q for _,q in v})>=3]
for o in sorted(out,key=lambda z:-abs(z[0])*min(1,z[1]/40)**.5)[:34]: print(round(o[0],2),*o[1:])
print('--- by luxury')
L={(d['run'],d['turn']):d for d in json.load(open(S+'lux.json'))}
q=collections.defaultdict(list); short=C()
for run,t,net,v,rs in rows:
    d=L.get((run,t)); 
    if not d: continue
    n=len(rs)
    for k in (d['lux'] or {}): q[k].append((net,run))
for k,v in sorted(q.items(),key=lambda z:sum(a for a,_ in z[1])/len(z[1]))[:16]: print(k,round(sum(a for a,_ in v)/len(v),2),len(v),len({r for _,r in v}))
print('--- worst runs')
w=collections.defaultdict(list)
for run,t,net,v,rs in rows: w[run].append((t,net,len(rs)))
for run,v in sorted(w.items(),key=lambda z:sum(x[1] for x in z[1]))[:14]: print(run[-22:],by[run,v[0][0]][0]['civ'][13:],[x for x in sorted(v) if x[1]][:9],'of',len(v))
