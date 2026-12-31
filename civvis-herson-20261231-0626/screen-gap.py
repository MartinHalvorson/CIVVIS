import csv,collections
from pathlib import Path
for g in ['dev','check']:
 stats=collections.Counter()
 ids=collections.defaultdict(set)
 for r in csv.DictReader(open('fuel-'+g+'.csv')):
  if not(int(r['gold'])>=100 and float(r['income'])>=0 and int(r['in_reach'])>=2 and int(r['quote'])>=10 and int(r['coal'])<10 and int(r['oilplants'])==0):continue
  kind='old' if int(r['rate'])<=0 or int(r['rate'])<int(r['net']) else 'new' if int(r['rate'])<int(r['gross']) else 'sufficient'
  stats[kind]+=1
  ids[kind].add(r['tag'])
 print(g,stats,{k:len(v) for k,v in ids.items()})
