from pathlib import Path
import csv,statistics as s,math,gzip
rows=[r for r in csv.DictReader(gzip.open('paired-games.csv.gz','rt'))if r['run'].startswith('uu-')]
def mean(a,k):
 values=[float(v['test_'+k])-float(v['base_'+k])for v in a if v['test_'+k]and v['base_'+k]]
 assert len(values)==len(a)
 return ('%+.2f ± %.2f'%(s.mean(values),s.stdev(values)/len(values)**.5)).replace('-','−')
out=['### What the two civilizations gave up','',
'The two civilizations paid different early costs. These comparisons follow inspection of the full results and are exploratory. Each row combines the two 48-map blocks for that civilization. The number of technologies is the count already completed. The last two columns track lost cities by turn 100 and over the full game.','',
'| Setting | Seat | Technologies at 60 | Science at 60 | Technologies at 100 | Production at 100 | Cities lost at 100 | All cities lost |',
'|---|---|---:|---:|---:|---:|---:|---:|']
for profile in ['unassisted','whole']:
 for civ in ['Maya','Nubia']:
  a=[r for r in rows if r['run'].startswith('uu-'+profile+'-'+civ+'-')]
  assert len(a)==96
  out.append('| '+' | '.join(['Mixed'if profile=='whole'else'Science without bonus',civ]+[mean(a,k)for k in ('techs_60','science_60','techs_100','production_100','cities_lost_100','cities_lost')])+' |')
  print(civ,profile)
  for g in ['1','2']:
   z=[row for row in a if row['run'].endswith('-'+g)]
   print(g,*[mean(z,k)for k in ('techs_60','population_60','techs_100','population_100')],[(sum(int(v[k+'_cities_'+str(t)])>0 for v in z)for k in [])for t in ()])
  print([[sum(int(v[k+'_cities_'+str(t)])>0 for v in a)for k in ('base','test')]for t in [40,60,100]],sum(int(v['base_win'])for v in a),sum(int(v['test_win'])for v in a))
out+=['','Maya knew fewer technologies on turn 60 in both unassisted blocks. The gap by turn 100 was smaller and more uncertain. Nubia accounted for 23 of the 24 fewer city losses by turn 100 in the primary test. A defensive rule that protects a city for one civilization can still delay research for another. Track Maya separately before extending the opening.']
Path('uu-profile.md').write_text('\n'.join(out)+'\n')
