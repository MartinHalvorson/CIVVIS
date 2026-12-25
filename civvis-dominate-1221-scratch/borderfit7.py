from borderfit6 import *
B2={**B,'nx':AR}
def sig(p): return (p['t'][8:],(p.get('f') or '-').replace('FEATURE_',''),(p.get('r') or '-').replace('RESOURCE_',''),(p.get('im') or '-')[12:],total(p))
if __name__=='__main__':
    M=run('nudge from bonus too',B2); run('  terrain 0',{**B2,'terrain':0}); run('  bonus out',{**B2,'bonusout':1}); run('  nr 2',{**B2,'nr':2}); run('  nr 4',{**B2,'nr':4}); run('  lake',{**B2,'lake':1})
    owned=lambda n:(lambda b,z,ce,oc:-sum(1 for x in nb(z) if x in b and b[x].get('oc')==oc and b[x].get('o',-1)!=-1)*n)
    for n in (-1,1): run('  owned neighbours %+d'%n,B2,extra=owned(n))
    river=lambda b,z,ce,oc:1 if b[z].get('ri') else 0
    run('  river +1',B2,extra=river); run('  river -1',B2,extra=lambda *a:-river(*a)); run('  fresh water -1',B2,extra=lambda b,z,ce,oc:-1 if b[z].get('fw') else 0)
    run('  hills -1',B2,extra=lambda b,z,ce,oc:-1 if 'HILLS' in b[z]['t'] else 0); run('  mountain 2 not 3',B2,extra=lambda b,z,ce,oc:-1 if 'MOUNTAIN' in b[z]['t'] else 0)
    run('  feature not counted in yields',B2,extra=lambda b,z,ce,oc:(Y[b[z].get('f')] if not b[z].get('yl') or b[z].get('f') else 0))
    run('  route -1',B2,extra=lambda b,z,ce,oc:-1 if b[z].get('rt') else 0)
    W=collections.Counter(); 
    for x,k,m in M:
        r,t,oc,ce,q,cd,u,b,own=x; e=[z for z in cd if k[z]==m]; W[(k[q]-m,sig(b[q]),sig(b[e[0]]),'turn %d'%t,r[-18:],q)]+=1
    for w,n in sorted(W.items(),key=str)[:60]: print(n,w)
