import json,gzip
e=[json.loads(l)for l in gzip.open('nubia.gz')]
for x in e:
 if x['kind']=='deal_offer'and x.get('verb')=='LUXURY_ANY':print("lux",x['turn'],x['target'],x['want'])
 if x['kind']=='state' and x.get('frame',0)==0 and x['turn']>=26:
  print(x['turn'],' '.join('%s%s/%s'%(c.get('producing','-').replace('BUILDING_','').replace('UNIT_','').replace('NUBIAN_',''),c.get('production_turns','-'),c.get('damage',0))for c in x['cities']),' '.join('%s%s,%s'% (u['kind'][5:7],u['x'],u['y'])for u in x['units']if 'TRADER' not in u['kind']),len(x['hostiles']),[(v['player'],v.get('at_war'))for v in x['rivals']if v.get('at_war')])
print(next((str(v)[:150]for x in e if x['kind']=='state'for v in x['hostiles']),None))
