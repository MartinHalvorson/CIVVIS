# onecity.py: great people whose shipped effect stays with one city or district, beside our entry
import sqlite3,os,json,subprocess
B=os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/")
g=sqlite3.connect(f"file:{B}DebugGameplay.sqlite?mode=ro",uri=True); l=sqlite3.connect(f"file:{B}DebugLocalization.sqlite?mode=ro",uri=True)
ours=json.loads(subprocess.check_output(['git','-C',os.path.expanduser('~/CIVVIS'),'show','origin/main:data/great_people.json']))
txt=dict(l.execute("select Tag,Text from LocalizedText where Language='en_US' and Tag like 'LOC_GREATPERSON%'"))
rows=g.execute("""select i.GreatPersonIndividualType,i.GreatPersonClassType,i.EraType,i.ActionCharges,i.ActionRequiresCompletedDistrictType,m.ModifierId,x.ModifierType,(select group_concat(Name||'='||Value,'; ') from ModifierArguments a where a.ModifierId=m.ModifierId)
 from GreatPersonIndividuals i join GreatPersonIndividualActionModifiers m using(GreatPersonIndividualType) join Modifiers x on x.ModifierId=m.ModifierId order by 1""").fetchall()
want=('SINGLE_CITY','PLAYER_DISTRICT_ADJUST','CITY_ADJUST','DISTRICT_ADJUST','EXTRA_DISTRICT')
by={}
for r in rows:
    if any(w in r[6] for w in want): by.setdefault(r[0],[]).append(r)
for k,v in by.items():
    s=k.replace('GREAT_PERSON_INDIVIDUAL_','').lower(); o=ours.get(s)
    print(f"{s} [{v[0][1][19:]} {v[0][2][4:]} x{v[0][3]} in {v[0][4]}] ours={json.dumps(o.get('effects')) if o else 'MISSING'}")
    for r in v: print('     ',r[6].replace('MODIFIER_',''),'|',r[7])
print(len(by),'people; roster',len(ours))
