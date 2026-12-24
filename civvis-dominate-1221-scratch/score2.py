# score2.py LOGDIR RUNDIR: the Empire category against each turn's last full frame, every reading of what counts
import json,glob,csv,collections,itertools,sys
G,RD=sys.argv[1:3]; P={}
for r in csv.reader(open(G+'/Game_PlayerScores.csv',errors='ignore')):
    r=[x.strip() for x in r]
    if r[0].isdigit() and int(r[1])<6: P[int(r[0]),r[1]]=[int(x) for x in r[2:9]]+[int(r[-1])]
WALL={'BUILDING_WALLS','BUILDING_CASTLE','BUILDING_STAR_FORT'}
OTH=['CAMPUS','HOLY_SITE','THEATER','COMMERCIAL_HUB','INDUSTRIAL_ZONE','HARBOR','ENTERTAINMENT_COMPLEX','DIPLOMATIC_QUARTER','GOVERNMENT','AERODROME','SPACEPORT']
R=[]
for p in '12345':
    last={}
    for l in open(glob.glob(RD+'/*-p%s/events.jsonl'%p)[0],errors='ignore'):
        if '"kind":"state"' not in l and '"kind": "state"' not in l: continue
        try: s=json.loads(l,strict=False)
        except: continue
        last[s['turn']]=s
    for t,s in last.items():
        if (t+1,p) not in P: continue
        c=s['cities']; k=collections.Counter(); wn=set()
        for y in c: wn|={w if isinstance(w,str) else w.get('type') for w in (y.get('wonders') or [])}
        for y in c:
            k['city']+=1; k['pop']+=y['pop']
            for x in y['districts']: k[x['type'][9:] if x.get('complete',True) else 'unf']+=1
            for b in y['buildings']: k['wonder' if b in wn else 'wall' if b in WALL else 'palace' if b=='BUILDING_PALACE' else 'bld']+=1
        R.append((p,t,P[t+1,p],k))
out=[]
for won,aq,dam,can,un,wl,pal in itertools.product((0,1),(0,2),(0,2),(0,2),(2,4),(0,1),(0,1)):
    e=collections.Counter(h[2]-(5*k['city']+k['pop']+2*sum(k[z] for z in OTH)+k['bld']+won*k['wonder']+aq*k['AQUEDUCT']+dam*k['DAM']+can*k['CANAL']+un*k['ROYAL_NAVY_DOCKYARD']+wl*k['wall']+pal*k['palace']) for p,t,h,k in R)
    out.append((e[0],dict(wonder=won,aq=aq,dam=dam,canal=can,dock=un,wall=wl,palace=pal),e.most_common(6)))
out.sort(key=lambda x:-x[0]); print(len(R))
for o in out[:6]: print(o)
json.dump(R,open('/private/tmp/claude-501/s/719078241382/scratchpad/scoreR.json','w'))
