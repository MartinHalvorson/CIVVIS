import sqlite3,sys,os
p=os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite")
c=sqlite3.connect('file:'+p.replace(' ','%20')+'?mode=ro',uri=True); q=lambda s,*a:c.execute(s,a).fetchall()
def mod(m,ind='    '):
    r=q("select ModifierType,SubjectRequirementSetId,OwnerRequirementSetId from Modifiers where ModifierId=?",m)
    a=q("select Name,Value from ModifierArguments where ModifierId=?",m)
    print(ind+m,r[0][0].replace('MODIFIER_','') if r else '?',dict(a))
    for rs in (r[0][1:] if r else ()):
        if rs: print(ind+'   req',rs,[(x,q("select RequirementType from Requirements where RequirementId=?",x)[0][0],dict(q("select Name,Value from RequirementArguments where RequirementId=?",x))) for (x,) in q("select RequirementId from RequirementSetRequirements where RequirementSetId=?",rs)])
    for n,v in a:
        if n=='ModifierId': mod(v,ind+'      -> ')
for who in sys.argv[1:]:
    t='LeaderTraits' if who.startswith('LEADER') else 'CivilizationTraits'; k='LeaderType' if who.startswith('LEADER') else 'CivilizationType'
    for (tr,) in q(f"select TraitType from {t} where {k}=?",who):
        print(who,tr); [mod(m) for (m,) in q("select ModifierId from TraitModifiers where TraitType=?",tr)]
if len(sys.argv)<2 or sys.argv[1]=='CIVILIZATION_ENGLAND':
    print(q("select * from Building_YieldChangesBonusWithPower where BuildingType in('BUILDING_FACTORY','BUILDING_BROADCAST_CENTER','BUILDING_RESEARCH_LAB','BUILDING_STOCK_EXCHANGE')"))
    print(q("select BuildingType,YieldType,YieldChange from Building_YieldChanges where BuildingType in('BUILDING_FACTORY','BUILDING_BROADCAST_CENTER','BUILDING_WORKSHOP','BUILDING_COAL_POWER_PLANT')"))
