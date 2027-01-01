#!/usr/bin/env python3
"""read_price.py ERR...: district placements (DP lines): price paid, price of the day, lowest since the slot opened."""
import sys,collections
for p in sys.argv[1:]:
    # which seats are ours: the gifted ones, or the PZ lines' given flag
    given=set(); rows=[]
    for l in open(p):
        f=l.strip().split('|')
        if f[0]=='PZ' and f[4]=='1': given.add((f[1],f[3]))
        if f[0]=='DP': rows.append((f[1],int(f[2]),f[3],f[4]=='1',f[6],float(f[7]),float(f[8]),float(f[9])))
    A=collections.defaultdict(lambda:[0,0,0,0])
    for s,t,pid,on,d,cost,now,low in rows:
        if t>100 or low>=1e6 or d in('government_plaza','diplomatic_quarter'): continue
        for b in ('t%d-%d'%(20*((t-1)//20)+1,20*((t-1)//20)+20),'to t100'):
            a=A['ours' if (s,pid) in given else 'others',b]; a[0]+=1; a[1]+=cost; a[2]+=now*.5; a[3]+=low*.5
    n=len({(s,pid) for s,t,pid,*_ in rows if (s,pid) in given}) or 1
    print(p); 
    for k in sorted(A): a=A[k]; print('  %s %s: placed %d, paid %.0f, day price %.0f, lowest %.0f (saves %.0f%%)'%(*k,a[0],a[1]/a[0],a[2]/a[0],a[3]/a[0],100*(1-a[3]/a[2])))
    print('  districts placed per own seat by t100: %.1f'%(A['ours','to t100'][0]/n))
