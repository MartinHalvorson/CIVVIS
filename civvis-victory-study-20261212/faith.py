from runner import *
assert (d/'equivalence.ok').read_text().strip()==sha()
data=json.loads((d/'flag-audit.json').read_bytes())['culture']
policies={'culture-faith-site-per-theater-3','culture-faith-opens-at-the-theaters','culture-faith-braves-the-barbarians'}
def on(n):return set(data[n]['on'])
assert on('shortSite')-on('cohort290')=={'culture-faith-site-per-theater-3'} and not on('cohort290')-on('shortSite')
for a,b in [('cohort290','shortFaith'),('cohortRecover','recoverFaith'),('withoutFaith','base')]:
 assert on(b)-on(a)==policies and not on(a)-on(b),(a,b,on(a)-on(b),on(b)-on(a))
print("All exact switch sets verified",flush=True)
if sys.argv[1]=='run':
 for i in range(4):
  arms=['shortSite','recoverFaith','shortFaith','withoutFaith']
  random.Random(12172026+i).shuffle(arms)
  for a in arms:
   simulate('culture',a,'allOpen',121288000+i*12,12,int((d/'faith.jobs').read_text()),['--victories','science,culture,domination,score,religious,diplomatic'])
