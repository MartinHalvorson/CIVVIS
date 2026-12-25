# do real floods, eruptions and storms come at OccurrencesPerGame per river, per volcano, per map? disasterrate.py
import os,re,collections,hashlib,math
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; seen=set()
E=collections.Counter(); O=collections.Counter(); byt=collections.Counter(); bye=collections.Counter(); cl=collections.defaultdict(lambda:[0,0.0]); turns=collections.Counter(); perriver=collections.Counter(); names=collections.Counter()
F={0:2.0,1:1.5,2:1.0}; V={0:4.0,1:2.5,2:1.5}; S={'Category-4 Hurricane':15,'Category-5 Hurricane':3,'Tornado Family':15,'Tornado Outbreak':3,'Significant Blizzard':8,'Crippling Blizzard':2,'Gradient Dust Storm':8,'Haboob Dust Storm':2,'Major Drought':23,'Withering Drought':5}
for g in sorted(os.listdir(G)):
    p=G+g+'/Game_RandomEvents.csv'
    if not os.path.exists(p): continue
    L=[l.strip() for l in open(p,errors='ignore')][1:]; key=hashlib.md5('\n'.join(L[:40]).encode()).hexdigest()
    if key in seen or len(L)<40: continue
    seen.add(key); mt=500 if g=='std1' else 250; e=collections.Counter(); o=collections.Counter()
    for i,l in enumerate(L):
        m=re.match(r'\d+, \d+, -?\d+, ',l)
        if m:
            c=[float(x) for x in l.split(',') if x.strip()]; r,v,cc=c[13],c[11],c[8]; turns[g]+=1
            for s,x in F.items(): e['flood %d'%s]+=r*x/mt
            for s,x in V.items(): e['eruption %d'%s]+=v*x/mt
            for n,x in S.items(): e[n]+=x/mt
            k=int(cc); cl[k][1]+=r*4.5/mt+v*8/mt
            continue
        k=l.split(', ')[1]; 
        if k=='STORM' and (i+1<len(L) and 'STORM MOVEMENT' in L[i+1]): continue
        if k in('STORM','DROUGHT'): o[l.split(', ')[3]]+=1; names[l.split(', ')[3]]+=1
        elif k in('FLOOD','ERUPTION'):
            s=int(re.search(r'Severity ?= ?(\d)',l)[1]); o['%s %d'%(k.lower(),s)]+=1
            t=[x for x in L[i:] if re.match(r'\d+, \d+, -?\d+, ',x)]
            if t: cl[int(float(t[0].split(',')[8]))][0]+=1
            if k=='FLOOD': perriver[(g,l.split(', ')[3])]+=1
    E.update(e); O.update(o)
    print('%-8s turns %4d floods %3d v %5.1f   eruptions %3d v %5.1f   storms %3d v %5.1f   droughts %3d v %5.1f'%(g,turns[g],sum(o['flood %d'%s] for s in F),sum(e['flood %d'%s] for s in F),sum(o['eruption %d'%s] for s in V),sum(e['eruption %d'%s] for s in V),sum(o[n] for n in S if 'Drought' not in n),sum(e[n] for n in S if 'Drought' not in n),sum(o[n] for n in S if 'Drought' in n),sum(e[n] for n in S if 'Drought' in n)))
print('%-24s %5s %7s %5s'%('class','seen','table','z'))
for k in sorted(E): print('%-24s %5d %7.1f %5.1f'%(k,O[k],E[k],(O[k]-E[k])/math.sqrt(E[k])))
print('by climate column: floods+eruptions seen v table',{k:(a,round(b,1)) for k,(a,b) in sorted(cl.items())}); print('unknown names',{k for k in O if k not in E}); print('floods a river',collections.Counter(perriver.values()))
