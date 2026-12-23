import json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; R='/Users/civvis/CIVVIS/data/'
U=json.load(open(R+'units.json')); B=json.load(open(R+'buildings.json')); C=collections.Counter
rows=json.load(open(S+'cstr.json'))
WALL={'BUILDING_WALLS':1,'BUILDING_CASTLE':2,'BUILDING_STAR_FORT':3}
def model(r):
    gar=max([U[g].get('strength',0) or 0 for g in r['gar'] if g in U and U[g].get('class')=='military']+[0])
    s=max(r['best']-10,gar,10)
    w=sum(b in WALL or b in('BUILDING_TSIKHE',) for b in r['b']); w=w if r['mw']-r['wd']>0 else 0
    s+=3*w
    n=sum(1 for d in r['ds'] if d['complete'] and d['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER') and not d['pillaged'])
    s+=2*n
    if r['ter'] and 'HILLS' in r['ter'][0]: s+=3
    if r['pal']: s+=3
    s-=round(r['dmg']/20)
    return s,gar,w,n
D=C(); by=collections.defaultdict(C)
for r in rows:
    s,gar,w,n=model(r); d=r['d']-s; D[d]+=1
    for k,v in (('walls',w),('districts',min(n,8)),('garrison',bool(gar)),('palace',r['pal']),('hills',bool(r['ter'] and 'HILLS' in r['ter'][0])),('gov',r['gov']),('best',r['best'])): by[k,v][d]+=1
print(sum(D.values()),'exact',D[0],D.most_common(16))
for k,v in sorted(by.items(),key=str): print(k,sum(v.values()),f'{v[0]/sum(v.values()):.0%}',v.most_common(6))
