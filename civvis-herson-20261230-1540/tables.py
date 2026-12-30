import json,csv,math,sys
from pathlib import Path
profiles=['mixed','science','unassisted']
if 'timing' in sys.argv:profiles+=['timing']
names=dict(mixed='Mixed',science='Assisted',unassisted='Unassisted',timing='Repeat')
dots=dict(zip(('settler-founds-close-to-home','settle-sooner','settler-turns-home-at-once'),('Search','Price','Immediate')))
data={p:json.load(open(p+'/study.json'))for p in profiles}
def signed(n):return f'{n:+.2f}'.replace('-','−')
def stat(a,k):
 m,se,n=a[k]['change'];return f'{signed(m)} ± {se:.2f}'
def result(x):return ' → '.join(map(str,x['win']['wins']))
def table(head,rows):
 print('| '+' | '.join(head)+' |')
 print('| --- | --- |'+' ---: |'*(len(head)-2))
 for r in rows:print('| '+' | '.join(r)+' |')
 print()
def each():
 for p in profiles:
  for tag in dots:
   if tag in data[p]:yield [names[p],dots[tag]],data[p][tag]
def wins(a):
 u,v=a['win']['wins'];p=a['p'];lo,hi=a['ci']
 return [*[result(z)for z in a['blocks']],f"{a['up']} / {a['down']}",signed((v-u)/3),f"{lo:+.1f} to {hi:+.1f}".replace('-','−'),f'{p:.4f}' if p>=.0001 else '<0.0001']
table(['Profile','Rule','Wins, first 150','Wins, next 150','Gains / losses','Change, pp','95% interval','Exact p'],[k+wins(a)for k,a in each()])
table(['Profile','Rule','Turn of city 3','Cities at 60','Techs at 60','Science at 60','Production at 100','CPU per turn, %','Time per turn, %'],[k+[stat(a,j)for j in ('city3','cities60','techs60','sci60','prod100','log_cpu','log_elapsed')]for k,a in each()])
table(['Profile','Rule','Travel turns','Founded','Taken by rivals','Taken by barbarians','Cities lost'],[k+[stat(a,j)for j in ('founder_age','founded','major_minor','barbarian','cityloss')]for k,a in each()])
for k,a in each():print(k,a['win']['wins'],a['science_win']['wins'],a['city3']['change'][2],a['founder_age']['change'][2],a['prod100']['change'][2],a['ci'])
