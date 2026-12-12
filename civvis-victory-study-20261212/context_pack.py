from package_study import *
sys.path.insert(0,str(out))
from collections import Counter
import replay_boards as replay
contexts={}
for rec in read(d/'board-selection.json'):
 tag=rec['tag']
 p=(d/'boards'/(tag+'.json'))
 expected=read(p)
 with replay.fetch(rec)as raw:
  markers=list(replay.snapshots(raw,rec['lane']))
 assert len(markers)==len(expected)
 for old,new in zip(expected,markers,strict=True):
  assert all(new[k]==v for k,v in old['marker'].items()),tag
 contexts[tag]={str(m['line']):m for m in markers}
 if len(contexts)%10==0:print(len(contexts),tag,flush=True)
dump_json(d/'board-context.json',contexts)
print('boards',sum(map(len,contexts.values())))
