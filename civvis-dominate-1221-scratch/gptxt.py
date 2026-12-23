import sqlite3,os
B=os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/")
l=sqlite3.connect(f"file:{B}DebugLocalization.sqlite?mode=ro",uri=True); g=sqlite3.connect(f"file:{B}DebugGameplay.sqlite?mode=ro",uri=True)
for n in ('NIKOLA_TESLA','JOSEPH_PAXTON','JOHN_A_ROEBLING','JANE_DREW','ALVAR_AALTO','CHARLES_CORREA','AETHELFLAED','SIMON_BOLIVAR','SUDIRMAN','TOGO_HEIHACHIRO','BI_SHENG','ADA_LOVELACE','HILDEGARD_OF_BINGEN'):
    i='GREAT_PERSON_INDIVIDUAL_'+n
    print('##',n,g.execute("select EraType,ActionCharges,ActionRequiresCompletedDistrictType,ActionRequiresOwnedTile,ActionRequiresMissingBuildingType,ActionRequiresCityGreatWorkObjectType from GreatPersonIndividuals where GreatPersonIndividualType=?",(i,)).fetchall())
    for q in ("GreatPersonIndividualActionModifiers","GreatPersonIndividualBirthModifiers"):
        for m, in g.execute(f"select ModifierId from {q} where GreatPersonIndividualType=?",(i,)):
            t=g.execute("select ModifierType,SubjectRequirementSetId from Modifiers where ModifierId=?",(m,)).fetchone()
            s=[x[0] for x in g.execute("select Text from ModifierStrings where ModifierId=?",(m,))]
            txt=[r[0] for k in s for r in l.execute("select Text from LocalizedText where Language='en_US' and Tag=?",(k,))]
            print('  ',q[21:30],m,t,g.execute("select Name,Value from ModifierArguments where ModifierId=?",(m,)).fetchall(),txt)
print('=====')
for r in g.execute("select GreatPersonIndividualType,ActionEffectTextOverride,BirthEffectTextOverride from GreatPersonIndividuals where ActionEffectTextOverride is not null and (GreatPersonIndividualType like '%AETHEL%' or GreatPersonIndividualType like '%BOLIVAR' or GreatPersonIndividualType like '%SUDIRMAN' or GreatPersonIndividualType like '%TOGO%')"):
    print(r[0],[x[0] for t in r[1:] if t for x in l.execute("select Text from LocalizedText where Language='en_US' and Tag=?",(t,))])
print(g.execute("select count(*) from GreatPersonIndividualActionModifiers where GreatPersonIndividualType like '%TOGO%'").fetchall())
