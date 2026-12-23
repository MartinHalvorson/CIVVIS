# Unclassified effects attached to things every civilization can own, beside our own data entry
import sqlite3,json,re,sys
R='/Users/civvis/civvis-main/'
db=sqlite3.connect('file:/Users/civvis/Library/Application Support/Sid Meier\'s Civilization VI/Cache/DebugGameplay.sqlite?mode=ro',uri=True)
q=lambda s,*a:db.execute(s,a).fetchall()
cov=json.load(open(R+'tools/modifier_coverage.json'))['effects']; done={k for k,v in cov.items() if v['status'] in('implemented','out-of-scope')}
J={n:json.load(open(f'{R}data/{n}.json')) for n in('districts','buildings','wonders','governments','policies','governors','techs','civics','tree_effects','improvements','projects','beliefs')}
trait={r[0] for r in q("select BuildingType from Buildings where TraitType is not null")}|{r[0] for r in q("select DistrictType from Districts where TraitType is not null")}|{r[0] for r in q("select ImprovementType from Improvements where TraitType is not null")}
SRC=sys.argv[1].split(',')
MAP={'DistrictModifiers':('DistrictType','DISTRICT_',['districts']),'BuildingModifiers':('BuildingType','BUILDING_',['buildings','wonders']),'GovernmentModifiers':('GovernmentType','GOVERNMENT_',['governments']),'TechnologyModifiers':('TechnologyType','TECH_',['tree_effects']),'CivicModifiers':('CivicType','CIVIC_',['tree_effects']),'PolicyModifiers':('PolicyType','POLICY_',['policies']),'GameModifiers':(None,None,[]),'ImprovementModifiers':('ImprovementType','IMPROVEMENT_',['improvements']),'BeliefModifiers':('BeliefType','BELIEF_',['beliefs']),'GovernorPromotionModifiers':('GovernorPromotionType','GOVERNOR_PROMOTION_',['governors']),'ProjectCompletionModifiers':('ProjectType','PROJECT_',['projects'])}
def eff(m):
    r=q('select dm.EffectType,dm.CollectionType,m.SubjectRequirementSetId from Modifiers m join DynamicModifiers dm using(ModifierType) where m.ModifierId=?',m)
    return r[0] if r else (None,None,None)
def leaves(m,depth=0):
    e,c,s=eff(m); a=dict(q('select Name,Value from ModifierArguments where ModifierId=?',m))
    if e and 'ATTACH_MODIFIER' in e and 'ModifierId' in a and depth<4: yield from leaves(a['ModifierId'],depth+1)
    else: yield m,e,a,s
alias={'government':'government_plaza','theater':'theater_square','water_entertainment_complex':'water_park'}
for t in SRC:
    col,pre,files=MAP[t]; cols=[c[1] for c in q(f'pragma table_info({t})')]
    rows=q(f'select {col or "NULL"},ModifierId from {t} order by 1')
    print('==',t,len(rows)); last=None
    for o,m in rows:
        if o in trait: continue
        for lm,e,a,s in leaves(m):
            if e in done or e is None: continue
            name=(o or '')[len(pre or ''):].lower(); name=alias.get(name,name)
            if name!=last:
                ours=next((J[f][k] for f in files for k in(J[f]) if k==name),None)
                if files==['tree_effects']: ours=(J['tree_effects']['techs'].get(name) or J['tree_effects']['civics'].get(name))
                txt=json.dumps(ours) if ours is not None else 'NOT FOUND BY NAME'
                m2=re.search(r'"effects": (\{.*)',txt); print(f'\n{name}  OURS {(m2[1] if m2 else txt)[:230]}'); last=name
            print(f'   {e.replace("EFFECT_","")} {",".join(f"{k}={v}" for k,v in a.items() if k not in("Tooltip",))[:90]} {("| "+s) if s else ""}'[:210])
