# per turn: land no major sees (log against the six seats), legal plots without/with a memory of cleared camps, and what was added
import sys,csv,json,glob; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from camps import dist,H
SHOW={}; FS={}; RK={}
WATER=('COAST','OCEAN')
GOODF=('None','FEATURE_FOREST','FEATURE_JUNGLE','FEATURE_MARSH','FEATURE_FLOODPLAINS','FEATURE_FLOODPLAINS_GRASSLAND','FEATURE_FLOODPLAINS_PLAINS','FEATURE_VOLCANIC_SOIL','-1')
def OK(q): return str(q.get('r','None')) in('None','-1','') and str(q.get('f')) in GOODF
def rank(camps,RK):
    import collections
    C=collections.defaultdict(list)
    for t,p in camps:
        if t<2 or t-1 not in RK: continue
        a,alive,maj,cs,W,_,land=RK[t-1]
        alive=[c for c in alive if c!=p]
        a=[q for q in a if q!=p]+[p]
        def d(q,S): return min((dist(q,c,W) for c in S),default=99)
        ever=[c for u,c in camps if u<t and c!=p]; own1=[c for u,c in camps if u==t and c!=p]
        M={'EVER far':lambda q:-d(q,ever),'camp near':lambda q:d(q,alive),'camp far':lambda q:-d(q,alive),'major near':lambda q:d(q,maj),'major far':lambda q:-d(q,maj),'cs near':lambda q:d(q,cs),'city far':lambda q:-min(d(q,maj),d(q,cs)),'city near':lambda q:min(d(q,maj),d(q,cs)),'sum camps far':lambda q:-sum(dist(q,c,W) for c in alive),'sum camps near':lambda q:sum(dist(q,c,W) for c in alive),'any far':lambda q:-min(d(q,maj),d(q,cs),d(q,alive))}
        out=[]
        for n,f in M.items():
            v=f(p); r=sum(f(q)<v for q in a)/max(1,len(a)-1); C[n].append(r)
        print('t%d'%t,p,'legal',len(a),'camp',d(p,alive),'ever',d(p,ever),'of best',max(d(q,ever) for q in a),'plots better',sum(d(q,ever)>d(p,ever) for q in a),'major',d(p,maj),'cs',d(p,cs),'| best possible: camp',max(d(q,alive) for q in a),'major',min(d(q,maj) for q in a),max(d(q,maj) for q in a))
    for n,v in C.items(): print('%-15s mean rank %.2f, first in %d of %d'%(n,sum(v)/len(v),sum(x==0 for x in v),len(v)))
def go(d,run,verbose=1):
    camps=[]; log={}
    for r in csv.reader(open(d+'/Barbarians.csv'),skipinitialspace=True):
        if len(r)==4 and '-' in r[3]: camps.append((int(r[0]),tuple(map(int,r[3].split('-')))))
        elif len(r)==7 and r[1].isdigit(): log[int(r[0])]=tuple(map(int,(r[1],r[3],r[4],r[5])))
    seats=[]; T={}
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        ev=[]; turn=0
        for l in open(f,errors='ignore'):
            if '"plots"' in l or '"kind":"state"' in l:
                try: e=json.loads(l,strict=False)
                except Exception: continue
                turn=e.get('turn',turn)
                if isinstance(e.get('plots'),list): ev.append((turn,'P',e['plots']))
                elif e.get('kind')=='state' and not e.get('frame'):
                    cs=[(c['x'],c['y']) for c in e.get('cities') or []]
                    for k in ('rivals','city_states','minors'):
                        for rv in e.get(k) or []:
                            if isinstance(rv,dict): cs+=[(c['x'],c['y']) for c in (rv.get('cities') or []) if isinstance(c,dict) and 'x' in c]
                    ev.append((turn,'C',cs)); ev.append((turn,'M',[(c['x'],c['y']) for rv in e.get('minors') or [] for c in (rv.get('cities') or []) if 'x' in c]))
        seats.append(ev)
        for u,k,p in ev:
            if k=='P':
                for q in p:
                    if q.get('t'): FS[q['x'],q['y']]=min(u,FS.get((q['x'],q['y']),999)); T[q['x'],q['y']]=q
    csc=set()
    for ev in seats:
        for _,k,p in ev:
            if k=='M': csc|=set(p)
    W=max(k[0] for k in T)+1; vis=[{} for _ in seats]; ptr=[0]*len(seats); seen={}; cities=set(); own={}
    print(d.split('/')[-1],'land known',sum(not any(w in q['t'] for w in WATER) for q in T.values())); rows=[]
    for t in range(1,max(log)+1):
        for i,ev in enumerate(seats):
            while ptr[i]<len(ev) and ev[ptr[i]][0]<=t:
                _,k,p=ev[ptr[i]]; ptr[i]+=1
                if k=='M': continue
                if k=='C': cities|=set(p)
                else:
                    for q in p:
                        xy=(q['x'],q['y'])
                        if 'vis' in q: vis[i][xy]=q['vis']
                        if 'o' in q: own[xy]=q['o']
                        if q.get('vis'): seen[xy]=(t,'BARBARIAN' in str(q.get('im')))
        landseen=sum(1 for xy,q in T.items() if not any(w in q['t'] for w in WATER) and any(v.get(xy) for v in vis))
        ever=[p for u,p in camps if u<=t]; gone={p for u,p in camps if u<=t and p in seen and seen[p][0]>=u and not seen[p][1]}
        alive=[p for p in ever if p not in gone]
        land=[xy for xy,q in T.items() if not any(w in q['t'] for w in WATER) and 'MOUNTAIN' not in q['t'] and not any(v.get(xy) for v in vis) and str(own.get(xy,-1)) in('-1','None')]
        land=[xy for xy in land if all(dist(xy,c,W)>=4 for c in cities|csc) and OK(T[xy])]
        a=[xy for xy in land if all(dist(xy,c,W)>=7 for c in alive)]; b=[xy for xy in a if all(dist(xy,c,W)>=7 for c in ever)]
        RK[t]=(list(a),list(alive),[c for c in cities-csc],list(csc),W,{xy:sum(1 for y2 in T if 0<dist(xy,y2,W)<=0) for xy in ()},[xy for xy in land]); rows.append((t,log.get(t),landseen,len(alive),len(a),len(b)));  SHOW.get(t) and print('t%d'%t,[(xy,T[xy]['t'][8:],T[xy].get('f'),'cs',min((dist(xy,c,W) for c in csc),default=0),'camp',min(dist(xy,c,W) for c in alive),'first seen',FS.get(xy)) for xy in a][:30])
    if verbose==1: return rank(camps,RK)
    for t,l,s,al,a,b in rows:
        if l and (t<=30 or t%5==0 or l[1]): print('t%d standing %d (mine %d) added %d | land seen by log %d, by six seats %d | legal %d, with memory %d'%(t,l[0],al,l[1],l[2]-l[3],s,a,b))
for x in sys.argv[1:]: go(*x.split('='))
