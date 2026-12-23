import json,glob,collections,os,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
g={}
for r in json.load(open(S+'grow.json')): g[r['run'],r['turn'],r['name']]=r
A=C();H=C();HS=collections.defaultdict(C);T=C();Ty=C();n=0;ex={};hsx=collections.defaultdict(list);am=[]
Tn=C(); ep=C(); epx={}
for f in sorted(glob.glob(S+'drift/civvis*.json')):
    d=json.load(open(f)); run=os.path.basename(f)[:-5]
    for c,v in d['amenities'].items():
        for t,x in v.items():
            A[x]+=1
            if x: am.append((run,int(t),c,x))
    for c,v in d['housing'].items():
        for t,x in v.items(): H[x]+=1
    for k,v in d['housing_sources'].items():
        c,s=k.rsplit('/',1)
        for t,x in v.items():
            HS[s][x]+=1
            if abs(x)>=1: hsx[s,x].append((run,int(t),c))
    for x in d['tiles']:
        p=x['plot']; dl={k:v for k,v in x['delta'].items() if abs(v)>.01}
        key=(p.get('im'),p.get('f'),p.get('r'),tuple(sorted(dl.items()))); T[key]+=1; ex.setdefault(key,(run,x)); Tn[run]+=1
    for x in d['episodes']:
        ep[x['yield'],x['persistent']]+=x['turns']
print('amenity model-host',sorted(A.items())); print('housing',sorted(H.items()))
for s,c in HS.items(): print('  ',s,{k:v for k,v in sorted(c.items()) if v>3})
print('tiles',sum(T.values()),len(T)); [print(v,k) for k,v in T.most_common(45)]
print(ep)
json.dump(am,open(S+'drift_am.json','w')); json.dump({f'{k[0]}|{k[1]}':v for k,v in hsx.items()},open(S+'drift_hs.json','w'))
