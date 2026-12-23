import json,collections,glob,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
rows=json.load(open(S+'cstr.json')); W=['BUILDING_WALLS','BUILDING_CASTLE','BUILDING_STAR_FORT','BUILDING_TSIKHE']
def res(r):
    n=sum(1 for d in r['ds'] if d['complete'] and not d['pillaged'] and d['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER'))
    return round(r['d']-(max(r['best']-10,10)+2*n+(3 if r['pal'] else 0)+3*len(set(r['b'])&set(W))),1)
R=[(res(r),r) for r in rows if not r['gar']]
ty=collections.defaultdict(C)
for x,r in R:
    if r['best']>=100: continue
    for t in {d['type'] for d in r['ds'] if d['complete']}: ty[t][x if x in(0,-2,-4,-3) else 'other']+=1
print('share at -2 by district present'); 
for t,c in sorted(ty.items(),key=lambda k:-k[1][-2]/sum(k[1].values())): print('  ',t,sum(c.values()),{k:round(v/sum(c.values()),2) for k,v in c.items()})
print('pillaged buildings/walls'); 
for want in (-3,-6,-9):
    s=[r for x,r in R if x==want and r['best']<100]; c=C((tuple(w[9:] for w in W if w in r['b']),r['mw'],r['mw']-r['wd']<=0) for r in s); print(want,c.most_common(6)); print('   runs',C((r['run'],r['c']) for r in s).most_common(4))
for want in (5,10):
    s=[r for x,r in R if x==want]; print(want,C((r['run'],r['best']) for r in s).most_common(8))
# rebuilt with the best ever strength seen so far in the run at the city level: is the gap the same for all cities of a turn?
by=collections.defaultdict(list)
for x,r in R: by[r['run'],r['t']].append(x)
same=sum(1 for v in by.values() if len(v)>2 and len(set(v))==1); print('turns where all cities share the gap',same,'of',sum(1 for v in by.values() if len(v)>2)); 
u=C(); 
for k,v in by.items():
    if len(v)>2:
        m=C(v).most_common(1)[0][0]
        for x in v: u[round(x-m,1)]+=1
print('gap relative to the turn\'s commonest',u.most_common(12))
