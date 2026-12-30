from explain import *
import math,re,statistics as st,csv
r=next(r for t,r in cases.items()if t.endswith('020543Z'))
def measure(name):
 folder='cost-'+name
 replay('./'+name,folder,r,55,why=False)
 assert gzip.open(folder+'/020543.jsonl.gz').read()==gzip.open('plain-'+name+'/020543.jsonl.gz').read()
 lines=Path(folder+'/020543.log').read_text()
 def counter(l):return int(re.search(r'(\d+)\s+'+l,lines)[1])
 return [counter('instructions retired'),counter('cycles elapsed')]
run=subprocess.Popen
subprocess.Popen=lambda command,**k:run(['/usr/bin/time','-l']+command,**k)
rows=[]
for n in range(12):
 result={name:measure(name)for name in ['before','after'][::1 if n%2==0 else -1]}
 rows.append([n]+result['before']+result['after'])
with open('cost.csv','w')as f:
 w=csv.writer(f);w.writerow(['pair','before_inst','before_cycles','after_inst','after_cycles']);w.writerows(rows)
for j in range(1,3):
 d=[100*math.log(x[j+2]/x[j]) for x in rows]
 print(['','instructions','cycles'][j],st.mean(d),st.stdev(d)/math.sqrt(len(d)))
