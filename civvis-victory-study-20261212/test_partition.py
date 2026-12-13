from tempfile import TemporaryDirectory
from pathlib import Path
import sys,os,json,hashlib
import join_tail as j
def write(p,arm,meta,first,n):
 p.mkdir(parents=True,exist_ok=True)
 (p/(arm+'.json')).write_text(json.dumps(meta))
 with (p/(arm+'.jsonl')).open('w')as f:
  for seed in range(first,first+n):
   print(json.dumps(dict(arm=meta['arm'],seed=seed,commit=j.spec['source'])),file=f)
 with (p/(arm+'.cpu')).open('w')as f:
  for a in range(first,first+n,32):
   print(json.dumps(dict(jobs=5,seconds=1.0,wall=1.0,seeds=list(range(a,a+32)))),file=f)
with TemporaryDirectory()as t:
 root=Path(t)
 j.main,j.tail,j.backup=[root/k for k in ['one','two','backup']]
 sys.argv.append('--join')
 for lane in ('science','culture'):
  names=j.initials(lane)
  for k in names:
   meta=dict(arm=dict(label=k,hash=k),stage='confirm',sha=j.doc['sha256'],lane=lane)
   write(j.main/lane,k,meta,j.start,192)
   write(j.tail/lane,k,meta,j.cut,640)
  for active in names[:2]:
   j.parent=lambda lane:('pid',active)
   j.run(lane)
  for k in names:
   info=json.loads((j.main/lane/(k+'.json')).read_bytes())
   assert j.check(j.main/lane/k,info)==set(range(j.start,j.start+192))|set(range(j.cut,j.end))
   assert j.check(j.backup/lane/k,info)==set(range(j.start,j.start+192))
print('verified join, inactive inputs only, resume and backup')
