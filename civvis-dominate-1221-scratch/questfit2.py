# questfit.py: size of the quest lists each rule gives a player on the turn of a roll, beside the rolled range and place
import re,collections,glob,json,os
D='/Users/civvis/CIVVIS/data/'; T=json.load(open(D+'techs.json')); V=json.load(open(D+'civics.json')); DI=json.load(open(D+'districts.json')); GP=json.load(open(D+'great_people.json'))
TE={'TECH_'+k.upper():v['era'] for k,v in T.items()}; CE={'CIVIC_'+k.upper():v['era'] for k,v in V.items()}
era=lambda s:max(T[s['tech']]['era'] if s.get('tech') else -1, V[s['civic']]['era'] if s.get('civic') else -1)
ORD=['holy_site','campus','encampment','harbor','aerodrome','commercial_hub','entertainment_complex','theater_square','industrial_zone','water_park','government_plaza','diplomatic_quarter','preserve']
NAME={'HOLY_SITE':'holy_site','CAMPUS':'campus','ENCAMPMENT':'encampment','HARBOR':'harbor','AERODROME':'aerodrome','COMMERCIAL_HUB':'commercial_hub','ENTERTAINMENT_COMPLEX':'entertainment_complex','THEATER':'theater_square','INDUSTRIAL_ZONE':'industrial_zone','WATER_ENTERTAINMENT_COMPLEX':'water_park','GOVERNMENT':'government_plaza','DIPLOMATIC_QUARTER':'diplomatic_quarter','PRESERVE':'preserve'}
CL=['GENERAL','ADMIRAL','ENGINEER','MERCHANT','PROPHET','SCIENTIST','WRITER','ARTIST','MUSICIAN']; GE={k.upper():v['era'] for k,v in GP.items()}
first={}; 
for v in GP.values(): first[v['kind'].upper()]=min(first.get(v['kind'].upper(),9),v['era'])
G='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); KW={'class type for Recruit':'RECRUIT','district type for Zone':'ZONE'}
res=collections.Counter()
for g,run in(('races1','single-20261224T214233Z'),('races2','single-20261224T225040Z')):
    rolls=collections.defaultdict(list); 
    for l in open(G+g+'/RandCalls.csv',errors='ignore'):
        c=l.rstrip('\n').split(', ')
        if len(c)>5:
            for a,k in KW.items():
                if a in c[5]: rolls[k,int(c[0])].append((int(c[1]),int(c[2])))
    got=collections.defaultdict(list)
    for p in range(1,6):
        old=None; prevs=[]
        for l in open(glob.glob(H+f'{run}/{run}-p{p}/events.jsonl')[0],errors='ignore'):
            if '"kind":"state"' not in l: continue
            e=json.loads(l,strict=False); now={(m.get('player',m.get('id')),q.get('type'),q.get('target')) for m in e.get('minors') or [] for q in m.get('quests') or []}
            if old is not None:
                for k in now-old: got[(k[1] or '')[6:].split('_')[0],e['turn']].append((p,re.sub('DISTRICT_|GREAT_PERSON_CLASS_','',str(k[2])),e,prevs))
            old=now; prevs=[x for x in prevs if x['turn']>=e['turn']-2]+[e]
    for (k,t),L in sorted(got.items()):
        if k not in('RECRUIT','ZONE'): continue
        r=rolls.get((k,t),[])+rolls.get((k,t-1),[])
        if len(r)!=1 or len(L)!=1: continue
        p,what,e,ps=L[0]; ok=False; tried=[]
        kongo=run.endswith('T214233Z') and p==2; maori=run.endswith('T225040Z') and p==5
        for st in ps+[e]:
            pe=max([TE.get(x,0) for x in st['techs']]+[CE.get(x,0) for x in st['civics']]+[0])
            if k=='ZONE':
                built={d['type'][9:] for c in st['cities'] for d in c['districts']}
                li=[d for d in ORD if era(DI[d])<=pe and not(d in('government_plaza','diplomatic_quarter') and any(NAME.get(b)==d for b in built)) and not(kongo and d=='holy_site')]; w=NAME.get(what,what)
            else:
                own=any(x.get('founder')==p for x in st.get('religions',[])); ex=[x[19:] for x in st.get('great_person_exhausted',[])]
                li=[c for c in CL if first[c]<=pe+1 and c not in ex and not(c=='PROPHET' and (own or kongo)) and not(maori and c=='WRITER')]; w=what
            tried.append((st['turn'],pe,len(li),li.index(w) if w in li else None)); ok|=tried[-1][2:]==r[0]
        res[k,ok]+=1; print(g,k,'t%d p%d'%(t,p),'rolled',r[0],what,'OK' if ok else 'MISS '+str(tried))
print(res)
