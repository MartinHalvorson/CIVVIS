from borderfit2 import *
import itertools
C=[x for x in cases([]) if x[4] in x[5] and not x[6]]
AR=('RESOURCECLASS_ARTIFACT',); BN=('RESOURCECLASS_BONUS',)
def run(nm,v,ringx=100,extra=None):
    hit=0; ch=0; miss=[]
    for x in C:
        run,t,oc,ce,q,cd,u,b,own=x
        k={z:cost2(b,z,ce,v)+ringx*dist(z,ce)+(extra(b,z,ce,oc) if extra else 0) for z in cd}; m=min(k.values()); hit+=k[q]==m; ch+=sum(z==m for z in k.values())/len(cd)
        if k[q]!=m: miss.append((x,k,m))
    print('%-46s %d of %d  %.1f%%  tie %.1f%%'%(nm,hit,len(C),100*hit/len(C),100*ch/len(C))); return miss
B={'bonusout':0,'waterres':1}
if __name__=='__main__':
    run('shipped, ring 200',{'bonusout':0}); M=run('+ no water cost on a resource',B)
    run('  bonus past ring 3 does not count',{'waterres':1}); run('  no nudge',{**B,'near':0}); run('  terrain 0',{**B,'terrain':0}); run('  yields 0',{**B,'yield':0}); run('  yields 2',{**B,'yield':2})
    run('  nudge from bonus too',{**B,'nx':AR}); run('  nudge from every resource',{**B,'nx':()}); run('  nudge ring 2',{**B,'nr':2}); run('  nudge ring 4',{**B,'nr':4}); run('  nudge ring 5',{**B,'nr':5}); run('  nudge bonus+ring 5',{**B,'nx':AR,'nr':5})
    run('  lake no water',{**B,'lake':1}); run('  improvement 0',{**B,'imp':0}); run('  improvement -50',{**B,'imp':-50})
    D=collections.Counter()
    from borderfit5 import sig
    for x,k,m in M:
        run_,t,oc,ce,q,cd,u,b,own=x; e=min(z for z in cd if k[z]==m); D[k[q]-m]+=1
    print(sorted(D.items()))
