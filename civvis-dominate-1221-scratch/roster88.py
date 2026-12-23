import json,re,sqlite3,os,urllib.parse
C=os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/")
ro=lambda f: sqlite3.connect('file:'+urllib.parse.quote(C+f)+'?mode=ro',uri=True)
db=ro('DebugGameplay.sqlite'); loc=ro('DebugLocalization.sqlite')
COST={1:60,2:120,3:240,4:420,5:660,6:960,7:1320}
ERA={e:i for i,e in enumerate(['ANCIENT','CLASSICAL','MEDIEVAL','RENAISSANCE','INDUSTRIAL','MODERN','ATOMIC','INFORMATION'])}
u=lambda k,**g: dict(gifts=dict(unit=k,unit_promoted=True,**g))
NEW={
 'gustavus_adolphus':u('bombard'),'rani_lakshmibai':u('cavalry'),'samori_ture':u('spec_ops'),'dandara':u('warrior_monk'),
 'francis_drake':u('privateer',district='harbor'),
 'yi_sun_sin':dict(effects={'coal_per_turn':1},**u('ironclad',district='harbor')),
 'franz_von_hipper':dict(effects={'coal_per_turn':1},**u('battleship',district='harbor')),
 'hanno_the_navigator':dict(gifts=dict(district='harbor',unit_class='naval_melee')),
 'artemisia':dict(effects={'naval_unit_promotion_level':1}),'himerios':dict(effects={'naval_unit_promotion_level':1}),
 'laskarina_bouboulina':dict(effects={'naval_unit_promotion_level':1}),'sergey_gorshkov':dict(effects={'naval_unit_promotion_level':1}),
 'james_of_st_george':dict(gifts=dict(buildings=['walls','castle'])),
 'james_watt':dict(effects={'factories_production':2},gifts=dict(district='industrial_zone',buildings=['workshop','factory'])),
 'giovanni_de_medici':dict(gifts=dict(district='commercial_hub',buildings=['market','bank'])),
 'colaeus':dict(effects={'faith':100}),
 'hildegard_of_bingen':dict(effects={'faith':100},gifts=dict(district='holy_site')),
 'margaret_mead':dict(effects={'culture':1000,'science':1000},gifts=dict(district='campus')),
 'galileo_galilei':dict(effects={'science_per_adjacent_mountain':250},gifts={}),
 'janaki_ammal':dict(effects={'science_per_rainforest':400},gifts={}),
 'mary_leakey':dict(effects={'science_per_artifact':350},gifts=dict(district='theater_square')),
 'bi_sheng':dict(gifts=dict(eurekas=['printing'])),'ada_lovelace':dict(gifts=dict(eurekas=['computers'])),
 'abdus_salam':dict(gifts=dict(district='campus',eurekas=sorted(k for k,v in json.load(open('data/techs.json')).items() if v.get('era')==7))),
 'grace_hopper':dict(effects={'free_technologies':2}),
 'sergei_korolev':dict(effects={'space_race_production':1500},gifts=dict(district='spaceport')),
 'irene_of_athens':dict(effects={'governor_titles':1},gifts=dict(district='commercial_hub')),
 'trung_trac':dict(effects={'war_weariness_reduction_pct':25},gifts=dict(district='encampment')),
 'joaquim_marques_lisboa':dict(effects={'war_weariness_reduction_pct':25}),
 'mary_katherine_goddard':dict(effects={'diplomatic_visibility':1},gifts=dict(district='commercial_hub')),
 'sarah_breedlove':dict(effects={'trade_partner_tourism_pct':25},gifts=dict(district='commercial_hub')),
}
FIX={
 'jakob_fugger':dict(effects={'gold':200}),
 'adam_smith':dict(effects={'gold':500,'governor_titles':1}),
 'joan_of_arc':dict(effects={'relics':1}),
 'douglas_macarthur':dict(effects={'oil_per_turn':1},**u('tank')),
 'chester_nimitz':dict(effects={'naval_raider_production_pct':20,'oil_per_turn':1},**u('submarine',district='harbor')),
 'dwight_eisenhower':dict(effects={'military_unit_production_pct':5}),
 'john_monash':dict(effects={'land_unit_promotion_level':1}),
 'clancy_fernando':dict(effects={'naval_unit_promotion_level':1}),
 'ahmad_shah_massoud':u('modern_at'),
 'carl_sagan':dict(effects={'space_race_production':3000},gifts=dict(district='spaceport')),
 'melitta_bentz':dict(effects={'trade_capacity':1,'trade_partner_tourism_pct':25}),
}
t=open('data/great_people.json').read(); old=json.loads(t)
enc=lambda o: json.dumps(o,ensure_ascii=False,separators=(',',':'))
rows=[]
for k,v in NEW.items():
    assert k not in old,k
    kind,era,ch,nm=db.execute("select GreatPersonClassType,EraType,ActionCharges,Name from GreatPersonIndividuals where GreatPersonIndividualType=?",('GREAT_PERSON_INDIVIDUAL_'+k.upper(),)).fetchone()
    row=loc.execute("select Text from LocalizedText where Language='en_US' and Tag=?",(nm,)).fetchone()
    name=row[0] if row else {'hanno_the_navigator':'Hanno the Navigator'}.get(k) or k.replace('_',' ').title(); 
    if not row: print('NO TEXT',k,nm,'->',name)
    e=ERA[era[4:]]
    o=dict(name=name,kind=kind.split('_')[-1].lower(),era=e,cost=COST[e])
    if ch!=1: o['charges']=ch
    o.update(v); rows.append((o['kind'],e,k,o))
rows.sort()
body=''.join('  %s: %s,\n'%(json.dumps(k),enc(o)) for _,_,k,o in rows)
for k,v in FIX.items():
    o={x:y for x,y in old[k].items() if x not in('effects','gifts')}; 
    m=o.pop('modifiers',None); o.update(v)
    if m: o['modifiers']=m
    pat=re.compile(r'^  "%s": \{.*\}(,?)$'%k,re.M); assert len(pat.findall(t))==1,k
    t=pat.sub(lambda m:'  "%s": %s%s'%(k,enc(o),m.group(1)),t)
i=t.index('{')+1
last=t.rstrip().rstrip('}').rstrip()
t=last+',\n\n'+body.rstrip().rstrip(',')+'\n}\n'
json.loads(t); open('data/great_people.json','w').write(t); print(len(json.loads(t)), len(old))
for r in rows: print(r[0],r[1],r[2],r[3]['name'])
