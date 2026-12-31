"""Reuse fixed baseline orders as soon as the first comparison has read them."""
from run_orders import *
def main(which):
 final=which+'-selected.json'
 rows=[];frames=0;changes=[]
 while True:
  try:
   pending=json.load(open(which+'-candidate.json'))['rows']
  except (FileNotFoundError,json.JSONDecodeError):
   time.sleep(8);continue
  for row in pending[len(rows):]:
   q=next(q for q in cases if q['tag']==row['tag'])
   count,nrules,d=compare(q,'selected')
   assert count==row['frames']and nrules==row['genome']
   frames+=count
   changes+=d
   rows.append(dict(tag=q['tag'],group=which,frames=count,genome=nrules,changed=len(d)))
   print(len(rows),q['tag'],count,nrules,len(d),str(d)[:220]if d else '',flush=True)
   Path(final).write_text(json.dumps(dict(count=frames,rows=rows,changes=changes)))
  if len(rows)==sum(q['group']==which for q in cases):break
  failed=Path('orders-'+which+'.log')
  assert not(failed.exists() and 'Traceback' in failed.read_text())
  time.sleep(8)
 print(len(rows),frames,len(changes),len(set(z['tag']for z in changes)))
if __name__=='__main__':main(sys.argv[1])
