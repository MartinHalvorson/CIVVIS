from package_study import *
sys.path.insert(0,str(out))
import sequences as seq
folder=out/'sequences'
panel=read(d/'board-selection.json')
assert len([r for r in panel if r['idx']<=4])==8
for item in panel:
 if item['idx']>4:continue
 a=seq.read(seq.path(d/'sequences',item));b=seq.read(seq.path(d/'sequences-extra',item))
 assert len(a)==len(b)
 buffered=[]
 for old,new in zip(a,b):
  assert all(new[k]==old[k]for k in set(old)&set(new))
  fields=list(old.keys())[:7]
  assert fields==['tag','lane','idx','line','turn','frame','prefix']
  for name in seq.names(item['lane'],item['idx']):
   fields.extend([name+'_hash',name+'_changed'])
  assert set(fields)==set(old)|set(new)
  allcells={**old,**new}
  buffered.append({k:allcells[k]for k in fields})
 dump_csv(seq.path(folder,item),buffered)
seq.report()
