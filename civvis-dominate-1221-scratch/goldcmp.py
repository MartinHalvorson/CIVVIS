# simulated Gold per city by source (GL lines) beside the live table of goldsrc.py. goldcmp.py LOG
import sys,re,collections,statistics as st
F=['cities','extra','tiles','spec','dist','build','routes','total','hub','market','bank','harbor','stock','pop']; A=collections.defaultdict(lambda:collections.Counter()); N=collections.Counter()
for l in open(sys.argv[1],errors='ignore'):
    if l.startswith('GL '):
        v=l.split()[1:]; t=int(v[0]); x=[float(z) for z in v[2:]]; N[t]+=1
        for k,z in zip(F,x): A[t][k]+=z
print('seats',dict(N)); T=(40,60,80,100)
print('%-10s'%'per city',*['%8s'%('t%d'%t) for t in T])
for k in F: print('%-10s'%k,*['%8.2f'%(A[t][k]/(N[t] if k=='cities' else A[t]['cities']) if A[t]['cities'] else 0) for t in T])
print('%-10s'%'multiple',*['%8.2f'%(A[t]['total']/max(.01,sum(A[t][k] for k in('tiles','spec','dist','build','routes')))) for t in T])
