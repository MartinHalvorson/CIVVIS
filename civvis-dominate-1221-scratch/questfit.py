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
        old=None; prev=None
        for l in open(glob.glob(H+f'{run}/{run}-p{p}/events.jsonl')[0],errors='ignore'):
            if '"kind":"state"' not in l: continue
            e=json.loads(l,strict=False); now={(m.get('player',m.get('id')),q.get('type'),q.get('target')) for m in e.get('minors') or [] for q in m.get('quests') or []}
            if old is not None:
                for k in now-old: got[(k[1] or '')[6:].split('_')[0],e['turn']].append((p,re.sub('DISTRICT_|GREAT_PERSON_CLASS_','',str(k[2])),e))
            old=now
    for (k,t),L in sorted(got.items()):
        if k not in('RECRUIT','ZONE'): continue
        r=rolls.get((k,t),[])+rolls.get((k,t-1),[])
        if len(r)!=1 or len(L)!=1: continue
        p,what,e=L[0]; pe=max([TE.get(x,0) for x in e['techs']]+[CE.get(x,0) for x in e['civics']]+[0])
        if k=='ZONE':
            built={d['type'][9:] for c in e['cities'] for d in c['districts']}
            al=[d for d in ORD if era(DI[d])<=pe]; al1=[d for d in al if not(d in('government_plaza','diplomatic_quarter') and any(NAME.get(b)==d for b in built))]
            w=NAME.get(what,what); print(g,k,'t%d p%d'%(t,p),'era',pe,'world',e['world_era'],'rolled',r[0],what,'| all',len(al),al.index(w) if w in al else None,'| less one-per-player',len(al1),al1.index(w) if w in al1 else None,'| built',sorted(built&{'GOVERNMENT','DIPLOMATIC_QUARTER','HARBOR','ACROPOLIS','OPPIDUM','MBANZA'}))
            res['ZONE all',(len(al),al.index(w) if w in al else None)==r[0]]+=1; res['ZONE less',(len(al1),al1.index(w) if w in al1 else None)==r[0]]+=1
        else:
            of=e.get('great_person_offers',{}); ex=[x[19:] for x in e.get('great_person_exhausted',[])]
            cur={c:GE.get(str(of.get('GREAT_PERSON_CLASS_'+c,{}).get('individual'))[24:]) for c in CL}
            li=[c for c in CL if c not in ex and first[c]<=pe+1 and not(c=='PROPHET' and (e.get('founded_religions') or c in ex))]
            print(g,k,'t%d p%d'%(t,p),'era',pe,'world',e['world_era'],'rolled',r[0],what,'| ours',len(li),li.index(what) if what in li else None,'religion',e.get('founded_religions'),'of',len(e.get('religions',[])),'offers era',cur)
            res['GP',(len(li),li.index(what) if what in li else None)==r[0]]+=1
print(res)
