import sys,collections,statistics as st
A=collections.defaultdict(dict); N=collections.defaultdict(list)
for l in open(sys.argv[1],errors='ignore'):
    f=l.split()
    if l.startswith('CAMPS ') and len(f)==7: A[f[1]][int(f[2])]=tuple(map(int,f[3:]))
    elif l.startswith('CAMPNEW '): N[f[1]].append(int(f[2]))
print(len(A),'games'); print('turn standing ever legal dark% (medians; range of ever)')
for t in (1,2,5,10,15,20,30,40,50,60,80,100,120):
    r=[(A[g][t],sum(x<=t for x in N[g])) for g in A if t in A[g]]
    if r: print('t%-4d %5.1f %5.1f %5.0f %4.0f%%   %d-%d (%d games)'%(t,st.mean(x[0][0] for x in r),st.mean(x[1] for x in r),st.median(x[0][1] for x in r),100*st.mean(x[0][2]/x[0][3] for x in r),min(x[1] for x in r),max(x[1] for x in r),len(r)))
