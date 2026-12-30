from compare import *
import re,math,csv,statistics
def cost(b,q):
 label='cost-'+b
 subprocess.Popen=timed_run
 plain=run(b,label,q,99,explain=False)
 expected=load('plain'if b=='before'else 'safe',q)
 assert plain==expected
 stderr=(Path(label)/(q['tag']+'.log')).read_text()
 return [int(re.search(r'(\d+)\s+'+suffix,stderr)[1])for suffix in ['instructions retired','cycles elapsed']]
original=subprocess.Popen
timed_run=lambda cmd,**kw:original(['/usr/bin/time','-l']+cmd,**kw)
q=next(q for q in cases if q['tag'].endswith('204824Z'))
data=[]
for i in range(12):
 group={}
 for b in (['before','chosen']if i%2==0 else ['chosen','before']):group[b]=cost(b,q)
 data.append([i,*group['before'],*group['chosen']])
 print(i,*data[-1][1:],flush=True)
with open('cost.csv','w',newline='')as f:
 writer=csv.writer(f)
 writer.writerow(['pair','inst_before','cycle_before','inst_after','cycle_after']);writer.writerows(data)
for k in [1,2]:
 ds=[100*math.log(r[k+2]/r[k]) for r in data]
 print(k,statistics.mean(ds),statistics.stdev(ds)/math.sqrt(len(ds)))
