import csv
from pathlib import Path
for g in ('dev','check'):
 a=list(csv.DictReader(open('follow-'+g+'.csv')))
 b=a
 groups=[('possible',a)]
 if Path('selected-'+g+'.csv').exists():
  bought={(x['tag'],x['t'])for x in csv.DictReader(open('selected-'+g+'.csv'))if x['ask']=='1' and x['frame']=='0'}
  groups.append(('first frame changes',[x for x in a if (x['tag'],x['t'])in bought]))
 for name,rows in groups:
  print(g,name,len(rows),len({x['tag']for x in rows}),'zero',sum(int(x['stock'])==0 for x in rows))
  for i in (1,2,3,5):
   keep=[x for x in rows if x['same'+str(i)]]
   print(i,'seen',len(keep),'1+ dark',sum(int(x['same'+str(i)])>=1 for x in keep),'2+ dark',sum(int(x['same'+str(i)])>=2 for x in keep),'stock<10',sum(int(x['coal'+str(i)])<10 for x in keep),'zero',sum(int(x['coal'+str(i)])==0 for x in keep))
