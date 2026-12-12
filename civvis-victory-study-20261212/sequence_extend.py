"""Run the remaining two Campus settings in isolation after the initial sequence panel completes."""
from package_study import *
sys.path.insert(0,str(out))
import sequences as seq
from types import SimpleNamespace
def extra(lane,idx):
 return ['base','no_campus-claims-the-free-slot-2','swap_campus-claims-the-free-slot', 'every-pad-holds-its-queue' if lane=='science' else 'swap_parity-upgrades-before-it-buys-3']
records=read(d/'board-selection.json')
dest=d/'sequences-extra'
if __name__=='__main__':
 for item in records:
  if item['idx']<=4:assert seq.path(d/'sequences',item).exists()
 seq.names=extra
 seq.boards.d=d
 dest.mkdir(exist_ok=True)
 for item in sorted(records,key=lambda r:(r['idx'],r['lane'])):
  if item['idx']>4:continue
  target=seq.path(dest,item)
  if target.exists():continue
  results=seq.observe(item,d/'decider')
  reference=seq.read(seq.path(d/'sequences',item))
  assert len(results)==len(reference)
  for old,new in zip(reference,results):
   assert all(str(new[k])==old[k]for k in set(old)&set(new)),(old['tag'],old['turn'],old['frame'])
  dump_csv(target,results)
