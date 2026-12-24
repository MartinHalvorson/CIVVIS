import json,glob,os,collections,xml.etree.ElementTree as ET
G='/Users/civvis/Library/Application Support/Steam/steamapps/common/Sid Meier\'s Civilization VI/Civ6.app/Contents/Assets/'
uu=set(); ui=set(); sea=set(); strat=set(); mom={}
for f in glob.glob(G+'Base/Assets/Gameplay/Data/*.xml')+glob.glob(G+'DLC/*/Data/*.xml'):
    if 'Scenario' in f or 'CivvisRival' in f: continue
    try: r=ET.parse(f).getroot()
    except Exception: continue
    for tab in r:
        for row in tab.iter():
            if row.tag not in('Row','Replace'): continue
            d=dict(row.attrib); d.update({c.tag:(c.text or '').strip() for c in row})
            if tab.tag=='Units':
                if d.get('TraitType'): uu.add(d['UnitType'])
                if d.get('Domain')=='DOMAIN_SEA': sea.add(d.get('UnitType'))
                if d.get('StrategicResource'): strat.add(d.get('UnitType'))
            if tab.tag=='Improvements' and d.get('TraitType') and 'MINOR' not in d['TraitType']: ui.add(d['ImprovementType'])
            if tab.tag=='Moments': mom[d.get('MomentType')]=d.get('EraScore')
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
R=[]; C=collections.Counter(); jobs=[]
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d); last=None; H=[]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']; H.append(e)
    for i in range(1,len(H)):
        a,b=H[i-1],H[i]
        if b['world_era']==a['world_era'] or not b['dark_age']: continue
        need=a['normal_age_threshold']-a['era_score']; w=[x for x in H[max(0,i-10):i]]; hm=a.get('historic_moments') or {}; hm=set(hm) if isinstance(hm,dict) else set()
        menu=collections.defaultdict(lambda:[999,0]); gold=max(x['gold'] for x in w)
        for x in w:
            left=x['era_countdown']
            for c in x['cities']:
                for y in c.get('buildable') or []:
                    if (y.get('p') or 999)<=left: menu[y['t']][0]=min(menu[y['t']][0],y['p'])
                for y in c.get('purchasable') or []:
                    if y.get('g') and y['g']<=x['gold']: menu[y['t']][1]=y['g']
        def can(s): return [k for k in menu if k in s]
        o=[]
        def first(m): return not any(k.startswith(m) for k in hm)
        if first('MOMENT_UNIT_CREATED_FIRST_DOMAIN_SEA') and can(sea): o.append(('ship',2))
        if first('MOMENT_UNIT_CREATED_FIRST_UNIQUE') and can(uu): o.append(('unique unit',4))
        if first('MOMENT_UNIT_CREATED_FIRST_REQUIRING_STRATEGIC') and can(strat): o.append(('strategic unit',2))
        if first('MOMENT_BUILDING_CONSTRUCTED_FIRST_UNIQUE') and False: pass
        tot=sum(v for _,v in o); C['dark']+=1
        if need<=4: C['short 1-4']+=1
        if tot>=need: C['could have been closed from the menu']+=1; 
        for n,_ in o:
            if tot>=need: C[n]+=1
        if tot>=need: R.append((g[11:26],b['turn'],'short',need,o,can(uu),can(sea)[:2],'gold',round(gold))); jobs+= [[g,x['turn']] for x in w]
print(dict(C)); [print(x) for x in R]; json.dump(jobs,open('era-jobs.json','w')); print(len(jobs),'boards'); print({k:v for k,v in mom.items() if k and any(s in k for s in('DOMAIN_SEA','FIRST_UNIQUE','REQUIRING_STRATEGIC','CORPS','HIGH_ADJ'))})
