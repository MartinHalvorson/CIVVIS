import json,collections,statistics as st,math,sys
S='/Users/civvis/civvis-dominate-1221-scratch/'; fa,fb=sys.argv[1:3]
R=lambda f:{(json.loads(l)['seed'],json.loads(l)['seat']):json.loads(l) for l in open(S+f)}
a,b=R(fa),R(fb); D=collections.defaultdict(list); W=collections.defaultdict(lambda:[0,0,0]); im=collections.defaultdict(lambda:[collections.Counter(),collections.Counter()])
for k in a.keys()&b.keys():
    x,y=a[k],b[k]; w=W[x['civ']]; w[0]+=1; w[1]+=x['won']; w[2]+=y['won']
    for m,n in zip(x['marks'],y['marks']):
        if m['turn']!=n['turn'] or not(m['alive'] and n['alive']): continue
        for f in('science','culture','faith','food','production','gold','pop','cities','techs','score'): D[(x['civ'],m['turn'],f)].append((m[f],n[f]))
T=sorted({k[1] for k in D}); print('marks',T)
for c in sorted(W):
    n,p,q=W[c]; print(f'\n{c}: seats {n} wins {p} -> {q}')
    for t in [t for t in T if t in(50,75,100,125,150)]:
        o=[]
        for f in('science','culture','faith','food','production','gold','pop','techs'):
            v=D[(c,t,f)]
            if len(v)<20: continue
            d=[j-i for i,j in v]; m=st.mean(d); s=st.pstdev(d)/math.sqrt(len(d)) or 1; o.append(f'{f} {st.mean(i for i,_ in v):.1f}{m:+.2f}(z{m/s:+.1f})')
        print('  t',t,'  '.join(o))
