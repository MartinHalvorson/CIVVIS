# Columns of the real game's rule tables that carry a non-default value and that tools/civ6_fidelity.py never names
import sqlite3,re,collections
R='/Users/civvis/civvis-plaza-buildings-wait-for-their-government-d010/'
src=open(R+'tools/civ6_fidelity.py').read()
db=sqlite3.connect('file:/Users/civvis/Library/Application Support/Sid Meier\'s Civilization VI/Cache/DebugGameplay.sqlite?mode=ro',uri=True)
T=['Buildings','Buildings_XP2','Districts','Districts_XP2','Units','Units_XP2','Improvements','Improvements_XP2','Policies','Policies_XP1','Governments','Governments_XP2','Technologies','Civics','Projects','Projects_XP1','Projects_XP2','Resources','Resource_Consumption','Features','Features_XP2','Routes','Routes_XP2','Terrains','BuildingPrereqs','MutuallyExclusiveBuildings','UnitPromotions','Governors','GovernorPromotions','Beliefs','GreatPersonClasses']
skip=re.compile(r'Name$|Description|Quote|Advisor|^Icon|Tooltip|Type$|PortraitImage|ShortName|Appeal$')
have={r[0] for r in db.execute("select name from sqlite_master where type='table'")}
for t in T:
    if t not in have: continue
    cols=[(c[1],c[4]) for c in db.execute(f'pragma table_info("{t}")')]
    out=[]
    for c,d in cols:
        if skip.search(c) or re.search(r'["\']%s["\']'%c,src): continue
        vals=[r[0] for r in db.execute(f'select "{c}" from "{t}"')]
        default=(d or '').strip("'\"")
        odd=[v for v in vals if v is not None and str(v)!=default and str(v) not in('0','','-1','0.0')]
        if odd: out.append(f'{c} ({len(odd)}/{len(vals)}: {", ".join(f"{k}x{n}" for k,n in collections.Counter(map(str,odd)).most_common(3))})')
    if out: print(f'{t}: '+' | '.join(out))
