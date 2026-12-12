from legacyrun import *
from legacy_evidence import flags
import study
arm=study.make('science','without18')
def tags(label):
 p=arm.path/(label+'.txt')
 return p.read_text().split()if p.is_file()else []
plan('modern','without18',tags('with'),tags('without'))
armed={}
for name in ('after','add18','deployed','without18'):
 armed[name]=set(flags('modern',specs('modern',name))['on'])
 print('fields',name,len(armed[name]),flush=True)
x=armed['add18']-armed['after'];y=armed['deployed']-armed['without18']
assert x==y==set(lists()['add18'])-set(lists()['after']),(x^y,len(x),len(y))
assert not (armed['after']-armed['add18'] or armed['without18']-armed['deployed'])
print('identical 18 fields on each background',flush=True)
for sample,(first,n)in samples.items():
 for i in range(0,n,10 if n==20 else 12):
  names=['without18'] if n==20 else ['deployed','without18']
  if i%24:names.reverse()
  for name in names:run('modern',name,sample,first+i,10 if n==20 else 12,1)
