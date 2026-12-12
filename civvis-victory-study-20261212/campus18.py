from legacyrun import *
from legacy_evidence import flags
import study
def setup():
 only=set(lists()['add18'])-set(lists()['after'])
 first='campus-claims-the-free-slot-2'
 second='campus-before-the-army-2'
 groups=[{first},{second},only-{first,second}]
 assert list(map(len,groups))==[1,1,16]
 def on(name):
  return set(flags('modern',specs('modern',name))['on'])
 off=on('without18')
 full=on('deployed')
 assert full-off==only and not off-full
 for i in range(1,7):
  remove=set().union(*(group for j,group in enumerate(groups)if not i&(1<<j)))
  name='subset18-'+str(i)
  a=study.Arm('science',name,remove=sorted(remove))
  def file(tag):
   p=a.path/(tag+'.txt')
   return p.read_text().split()if p.is_file() else []
  plan('modern',name,file('with'),file('without'))
  measured=on(name)
  assert measured==full-remove,(name,measured^(full-remove))
  print(name,sorted(measured-off) if i<4 else 'missing '+str(sorted(full-measured)),flush=True)
if __name__=='__main__':
 if sys.argv[1]=='register':setup()
 if sys.argv[1]=='run':
  for sample,(first,n)in samples.items():
   step=10 if n==20 else 12
   for k in range(0,n,step):
    seq=list(range(1,7))
    random.Random(first+k+1800).shuffle(seq)
    for i in seq:run('modern','subset18-'+str(i),sample,first+k,step,3)
