import sqlite3,os,sys,re,subprocess
db=os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite")
c=sqlite3.connect('file:'+db.replace(' ','%20')+'?mode=ro',uri=True); q=lambda s,*a:c.execute(s,a).fetchall()
def req(rs):
    return '&'.join(re.sub('^REQUIRES_','',x)[:44] for (x,) in q("select RequirementId from RequirementSetRequirements where RequirementSetId=?",rs)) if rs else ''
def show(m,d=0):
    r=q("select ModifierType,SubjectRequirementSetId,OwnerRequirementSetId from Modifiers where ModifierId=?",m)
    if not r: return m
    a=dict(q("select Name,Value from ModifierArguments where ModifierId=?",m)); t=r[0][0].replace('MODIFIER_','').replace('PLAYER_','P_').replace('ADJUST_','')
    if 'ModifierId' in a and d<2: return show(a['ModifierId'],d+1)+(' [if '+req(r[0][1] or r[0][2])+']' if (r[0][1] or r[0][2]) else '')
    s=t+' '+','.join(f"{v}" for k,v in a.items())
    rq=[req(x) for x in r[0][1:] if x]
    return s[:110]+(' [if '+' '.join(rq)[:90]+']' if rq else '')
for lead in sys.argv[1:]:
    civ=q("select CivilizationType from CivilizationLeaders where LeaderType=?",'LEADER_'+lead)
    civ=civ[0][0] if civ else None
    print('##',lead,civ)
    for tab,col,v in (('CivilizationTraits','CivilizationType',civ),('LeaderTraits','LeaderType','LEADER_'+lead)):
        for (t,) in q(f"select TraitType from {tab} where {col}=?",v):
            ms=[m for (m,) in q("select ModifierId from TraitModifiers where TraitType=?",t)]
            if t.endswith('MAJOR_CIV') or not ms: continue
            seen=[]
            for m in ms:
                s=show(m); k=re.sub(r'ERA_\w+','ERA',s)
                if k not in seen: seen.append(k)
            print(' ',t.replace('TRAIT_CIVILIZATION_','C:').replace('TRAIT_LEADER_','L:')); [print('     ',s) for s in seen[:9]]; 
            if len(seen)>9: print('      ... +',len(seen)-9)
