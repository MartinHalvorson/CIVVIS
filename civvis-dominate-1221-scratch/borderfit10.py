from borderfit8 import *
import borderfit2, borderfit8
from droughtplots import board
old=total
def tot(p): return 0 if p.get('f')=='FEATURE_ICE' else old(p)
borderfit8.total=tot
V={'T':ZERO,'art':1,'nr':5}
M=go('ice yields nothing',V)
go('  mountain/ice',{**V,'T':lambda t:'MOUNTAIN' in t}); go('  database terrain',{**V,'T':DBT})
# resources not yet revealed: does the border go for them?
last={}
hid=ch=n=0
for x in C:
    r,t,oc,ce,q,cd,u,b,own=x; run=r[:-3]
    if run not in last: last[run]=board(run,140)
    L=last[run]; k={z:cost3(b,z,ce,V) for z in cd}; m=min(k.values()); best=[z for z in cd if k[z]==m]
    ring=min(dist(z,ce) for z in cd)
    h=[z for z in cd if dist(z,ce)==ring and not b[z].get('r') and CLS.get(L.get(z,{}).get('r'))=='RESOURCECLASS_STRATEGIC']
    if h and not any(b[z].get('r') for z in cd if dist(z,ce)==ring): n+=1; hid+=q in h; ch+=sum(z in best for z in h)/len(best)
print('a strategic resource nobody has revealed lay in the nearest ring: %d times; taken %d, expected %.1f if it does not count'%(n,hid,ch))
