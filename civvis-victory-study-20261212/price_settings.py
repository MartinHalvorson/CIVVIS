from runner import *
assert (d/'equivalence.ok').read_text().strip()==sha()
x=json.loads((d/'flag-audit.json').read_bytes())['culture']
a,b,c=[set(x[k]['on'])for k in ['base','cohort290','cohortRecover']]
assert c-b==(a-b)&dropped('culture') and b-c=={'siege-is-progress-2'}
lists=[('allOpen','culture',key) for key in ('cohort290','base','cohortRecover')]+[('religiousOpen','science','base'),('allOpen','science','base')]
for i in range(4):
 todo=lists.copy()
 if i:random.Random(i+122023).shuffle(todo)
 for stage,lane,label in todo:
  options=['--victories','science,culture,domination,score,religious'+(',diplomatic'if stage=='allOpen'else '')]
  f=d/'price-settings.jobs'
  simulate(lane,label,stage,121288000+i*12,12,int(f.read_text()) if f.exists()else 1,options)
