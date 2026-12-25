# borderfit.py RUNGLOB…: how often is the plot Culture took among the cheapest by a formula? variants compared
import glob,os,sys,collections,sqlite3,pickle,re
from borderpick import picks,nb,dist
c=sqlite3.connect('/private/tmp/claude-501/s/719078241382/scratchpad/dg.sqlite')
YT=['YIELD_FOOD','YIELD_PRODUCTION','YIELD_GOLD','YIELD_SCIENCE','YIELD_CULTURE','YIELD_FAITH']
Y=collections.Counter()
for t,col in(('Terrain_YieldChanges','TerrainType'),('Feature_YieldChanges','FeatureType'),('Resource_YieldChanges','ResourceType')):
    for a,b in c.execute(f'select {col},YieldChange from {t}'): Y[a]+=b
INF=dict(c.execute('select TerrainType,InfluenceCost from Terrains')); CLS=dict(c.execute('select ResourceType,ResourceClassType from Resources'))
NW={a for a,b in c.execute('select FeatureType,NaturalWonder from Features') if b}
def total(p): return sum(p['yl']) if p.get('yl') else Y[p['t']]+Y[p.get('f')]+Y[p.get('r')]
def cost(b,q,ce,v):
    p=b[q]; k=100*dist(q,ce)+INF.get(p['t'],2)*v.get('terrain',1)
    if p.get('w'): k+=v.get('water',25)
    im=p.get('im')
    if im: k+=100 if 'BARB' in im else v.get('imp',-5)
    if p.get('r') and (CLS.get(p['r']) not in v.get('noclass',())): k-=v.get('res',105)
    if p.get('f') in NW: k-=v.get('nw',105)
    k-=total(p)*v.get('yield',1)
    if v.get('near',1):
        for n in nb(q):
            a=b.get(n)
            if a is None or a.get('o',-1)!=-1: continue
            if a.get('f') in NW: k-=1
            if dist(n,ce)<=3 and a.get('r') and CLS.get(a['r']) not in('RESOURCECLASS_BONUS','RESOURCECLASS_ARTIFACT'): k-=1
    return k
def cases(globs):
    pk='/private/tmp/claude-501/s/719078241382/scratchpad/border_cases.pkl'
    if os.path.exists(pk): return pickle.load(open(pk,'rb'))
    out=[]
    for g in globs:
        for f in sorted(glob.glob(os.path.expanduser(g)+'/events.jsonl')):
            for t,oc,ce,qs,b in picks(f):
                if len(qs)!=1: continue
                own={q for q,p in b.items() if p.get('oc')==oc and p.get('o',-1)!=-1}
                cand={n for q in own for n in nb(q) if 0<=n[1]<46 and dist(n,ce)<=5 and not(n in b and b[n].get('o',-1)!=-1)}
                unk=[n for n in cand if n not in b]; cand=[n for n in cand if n in b]
                near={n for q in cand for n in nb(q)}|set(cand)
                out.append((f.split('/')[-2],t,oc,ce,qs[0],cand,len(unk),{n:b[n] for n in near if n in b},len(own)))
    pickle.dump(out,open(pk,'wb')); return out
V={'ours':{}, 'no neighbour nudge':{'near':0},'no terrain':{'terrain':0},'no yields':{'yield':0},'no water':{'water':0},'hidden artifacts':{'noclass':('RESOURCECLASS_ARTIFACT',)}}
if __name__=='__main__':
    C=cases(sys.argv[1:]); print(len(C),'single arrivals; not adjacent',sum(q not in cd for _,_,_,_,q,cd,*_ in C),'unseen candidates in',sum(u>0 for *_,u,_,_ in [(x[0],x[6],x[7],x[8]) for x in C]))
    for nm,v in V.items():
        hit=n=0; chance=0; ring=0; worse=collections.Counter()
        for run,t,oc,ce,q,cd,u,b,own in C:
            if q not in cd or u: continue
            k={x:cost(b,x,ce,v) for x in cd}; m=min(k.values()); tie=sum(z==m for z in k.values()); n+=1; hit+=k[q]==m; chance+=tie/len(cd); worse[min(200,int((k[q]-m)//10*10))]+=1
        print('%-20s cheapest %d of %d (%.1f%%), by chance %.1f%%'%(nm,hit,n,100*hit/n,100*chance/n),sorted(worse.items())[:12])
