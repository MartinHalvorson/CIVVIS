import sys,glob,re,collections
import xml.etree.ElementTree as ET
G='/Users/civvis/Library/Application Support/Steam/steamapps/common/Sid Meier\'s Civilization VI/Civ6.app/Contents/Assets/'
want=sys.argv[1:]
T=collections.defaultdict(list); M={}; A=collections.defaultdict(dict); src={}
for f in glob.glob(G+'Base/Assets/Gameplay/Data/*.xml')+glob.glob(G+'DLC/*/Data/*.xml'):
    if 'Scenario' in f or 'CivvisRival' in f: continue
    try: r=ET.parse(f).getroot()
    except Exception: continue
    for tab in r:
        for row in tab.iter():
            if row.tag not in('Row','Replace','Delete','Update'): continue
            d=dict(row.attrib); d.update({c.tag:(c.text or '').strip() for c in row})
            if row.tag in('Delete','Update'):
                if tab.tag in('TraitModifiers','Modifiers','ModifierArguments') and any(w in str(d) for w in want): print(row.tag,tab.tag,d,f.split('/')[-1])
                continue
            if tab.tag=='TraitModifiers': T[d.get('TraitType')].append(d.get('ModifierId')); src[d.get('ModifierId')]=f.split('/')[-1]
            elif tab.tag=='Modifiers': M[d.get('ModifierId')]=(d.get('ModifierType'),d.get('OwnerRequirementSetId'),d.get('SubjectRequirementSetId'))
            elif tab.tag=='ModifierArguments': A[d.get('ModifierId')][d.get('Name')]=d.get('Value')
for t in sorted(T,key=str):
    if any(w in str(t) for w in want):
        for m in T[t]:
            print(t,'|',m,'|',M.get(m),'|',A.get(m),'|',src[m])
            inner=A.get(m,{}).get('ModifierId')
            if inner: print('      ->',inner,M.get(inner),A.get(inner))
