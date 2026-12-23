import json,collections
exec(open('lux2.py').read().split("tot=lambda")[0])
tot=lambda c:c['amenities']-c['amenities_luxuries']-c['amenities_needed']
prev={}
P={(d['run'],d['turn']):d for d in D}
def rows():
    for d in D:
        cs=d['cities']; lux=d['lux'] or {}; r=6 if 'AZTEC' in str(d['civ']) else 4
        reaches=sorted([6 if k in('RESOURCE_CINNAMON','RESOURCE_CLOVES') else r for k,v in lux.items() if v>0],reverse=True)
        host=[c['amenities_luxuries'] for c in cs]
        if len(cs)<=r or not reaches or sum(host)!=sum(min(x,len(cs)) for x in reaches): continue
        yield d,cs,reaches,host
c=C(); n=0; lag=C(); ex=[]
for d,cs,re,host in rows():
    n+=1; b=[tot(x) for x in cs]; got=alloc(b,re,lambda i:i)
    if got==host: c['exact']+=1; continue
    fin=lambda g:sorted(x+y for x,y in zip(b,g))
    c['same spread, ties only' if fin(got)==fin(host) else 'different spread']+=1
    p=P.get((d['run'],d['turn']-1)); 
    if p:
        pb={x['id']:tot(x) for x in p['cities']}
        if all(x['id'] in pb for x in cs):
            b2=[pb[x['id']] for x in cs]; g2=alloc(b2,re,lambda i:i); f2=lambda g:sorted(x+y for x,y in zip(b2,g))
            lag['last turn: exact' if g2==host else 'last turn: ties only' if f2(g2)==f2(host) else 'last turn: different',fin(got)==fin(host)]+=1
    if fin(got)!=fin(host) and len(ex)<9 and len(cs)<9: ex.append((d['run'][-16:],d['turn'],len(re),[(x['id']>>16,x['pop'],y,g,h) for x,y,g,h in zip(cs,b,got,host)]))
print(n,c); print(lag); [print(e) for e in ex]
