from package_study import *
import sys
sys.path.insert(0,str(out))
import pace
results=[]
base=read(d/'batches.json')
for i,r in enumerate(pace.table("batches"),1):
 if r["era"]=="old":continue
 doc=read(Path('docs/gene_screens')/r['batch'])
 assert doc['profile']['build']['commit']==r['commit']
 results.extend(pace.collect('initial',i,doc))
for r in pace.table("followup/sources"):
 p=d/('7048.json' if r['version']=='1' else r['file'][-9:-5]+'.json')
 assert full(p)==r['sha256']
 results.extend(pace.collect('later',r['version'],read(p)))
dump_csv(out/"pace.csv", results)
pace.report()
