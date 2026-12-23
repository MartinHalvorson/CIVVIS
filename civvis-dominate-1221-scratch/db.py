import sqlite3,sys,os
sys.argv=[sys.argv[0]]+sys.argv[1:]
p=os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite")
c=sqlite3.connect('file:'+p.replace(' ','%20')+'?mode=ro',uri=True); q=lambda s,*a:c.execute(s,a).fetchall()
def mod(m,ind='    '):
    r=q("select ModifierType,SubjectRequirementSetId,OwnerRequirementSetId from Modifiers where ModifierId=?",m)
    a=q("select Name,Value from ModifierArguments where ModifierId=?",m)
    print(ind+m,r[0][0].replace('MODIFIER_','') if r else '?',dict(a))
    if r:
        e=q("select CollectionType,EffectType from DynamicModifiers where ModifierType=?",r[0][0]); print(ind+'  ',e)
        for rs in r[0][1:]:
            if rs: print(ind+'   req',rs,[(x,q("select RequirementType from Requirements where RequirementId=?",x)[0][0],dict(q("select Name,Value from RequirementArguments where RequirementId=?",x))) for (x,) in q("select RequirementId from RequirementSetRequirements where RequirementSetId=?",rs)])
    for n,v in a:
        if n=='ModifierId': mod(v,ind+'      -> ')
for spec in sys.argv[1:]:
    t,col,val=spec.split(':'); print('##',spec); [mod(m) for (m,) in q(f"select ModifierId from {t} where {col}=?",val)]
