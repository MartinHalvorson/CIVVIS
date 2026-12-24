# every shipped trait modifier of a playable leader or civilization, one line each, agendas left out
import glob,collections,xml.etree.ElementTree as ET
G='/Users/civvis/Library/Application Support/Steam/steamapps/common/Sid Meier\'s Civilization VI/Civ6.app/Contents/Assets/'
T=collections.defaultdict(list); M={}; A=collections.defaultdict(dict); LT=collections.defaultdict(list); CT=collections.defaultdict(list); CL=collections.defaultdict(list)
def d_(row):
    d=dict(row.attrib); d.update({c.tag:(c.text or '').strip() for c in row}); return d
for f in sorted(glob.glob(G+'Base/Assets/Gameplay/Data/*.xml')+glob.glob(G+'DLC/*/Data/*.xml')):
    if 'Scenario' in f or 'CivvisRival' in f: continue
    try: r=ET.parse(f).getroot()
    except Exception: continue
    for tab in r:
        for row in tab.iter():
            if row.tag not in('Row','Replace'): continue
            d=d_(row)
            if tab.tag=='TraitModifiers' and d.get('ModifierId') not in T[d.get('TraitType')]: T[d.get('TraitType')].append(d.get('ModifierId'))
            elif tab.tag=='Modifiers': M[d.get('ModifierId')]=(d.get('ModifierType'),d.get('OwnerRequirementSetId'),d.get('SubjectRequirementSetId'))
            elif tab.tag=='ModifierArguments': A[d.get('ModifierId')][d.get('Name')]=d.get('Value')
            elif tab.tag=='LeaderTraits': LT[d.get('LeaderType')].append(d.get('TraitType'))
            elif tab.tag=='CivilizationTraits': CT[d.get('CivilizationType')].append(d.get('TraitType'))
            elif tab.tag=='CivilizationLeaders': CL[d.get('CivilizationType')].append(d.get('LeaderType'))
def show(t):
    for m in T.get(t,[]):
        a={k:v for k,v in A.get(m,{}).items()}; mm=M.get(m) or ('?',None,None)
        print('   ',m,'|',mm[0].replace('MODIFIER_PLAYER_',''),'|',mm[2] or '','|',' '.join('%s=%s'%x for x in a.items())[:120])
for c in sorted(CL,key=str):
    if not c or 'BARB' in c or 'FREE' in c or not CT.get(c): continue
    ls=[l for l in CL[c] if l and 'MINOR' not in l]
    if not ls or len(ls)==0 or 'CIVILIZATION_' not in c: continue
    ct=[t for t in CT[c] if T.get(t) and 'MINOR' not in t]
    if ct: print('##',c); [show(t) for t in ct]
    for l in ls:
        lt=[t for t in LT.get(l,[]) if T.get(t) and 'AGENDA' not in t and 'MINOR' not in t and 'CITY_STATE' not in t]
        if lt: print('  #',l); [show(t) for t in lt]
