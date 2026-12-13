"""Join complete slices from a parallel run of the same test. No outcomes displayed."""
from pathlib import Path
from hashlib import sha256
from datetime import datetime,timezone
import os,sys,json,subprocess as sp,shutil
root=Path(os.environ['C'])
d=Path(os.environ['D'])
assert root.name==(d/'modern-id').read_text().strip()
main=root/'confirm'
tail=root/'confirm-tail'
backup=root/'original-blocks'
backup.mkdir(exist_ok=True)
doc=json.loads((main/'protocol.json').read_bytes())
spec=doc['design']
assert spec['role']=='primary' and spec['n']==2560 and spec['block']==32
start=spec['first']
cut=start+32*60
end=start+spec['n']
def initials(lane):
 return [f['label']for f in doc['fields'][lane]]
def parent(lane):
 lines=sp.check_output(['ps','-U',os.environ['USER'],'-o','pid=,ppid=,command='],text=True).splitlines()
 anchor=str(d/'fresh_run.py')+' confirm '+lane+' '+('11' if lane=='science' else '9')
 proc=[l.split(None,2)for l in lines if len(l.split(None,2))==3]
 pids={pid for pid,ppid,line in proc if line.endswith(anchor) and 'Python' in line.split()[0] and ' -B ' in line}
 if not pids:
  raise RuntimeError("cannot identify active driver")
 assert len(pids)==1
 children=[(pid,line) for pid,ppid,line in proc if ppid in pids and line.startswith(str(root/'race')+' ')]
 if not children:return ('switching',None)
 [(pid,line)]=children
 cmd=line.split()
 path=Path(cmd[cmd.index('--out')+1]); assert path.parent==main/lane and path.stem in initials(lane)
 return (pid,path.stem)
def check(p,meta):
 a=[]
 with p.with_suffix('.jsonl').open('rb') as src:
  for line in src:
   r=json.loads(line)
   assert r['arm']['hash']==meta['arm']['hash'] and r['commit']==spec['source']
   a.append(r['seed'])
 assert len(a)==len(set(a))
 cpu=[json.loads(s) for s in p.with_suffix('.cpu').read_bytes().splitlines()]
 assert all(0<r['jobs']<=12 and len(r['seeds'])==32 and r['seconds']>0 and r['wall']>0 for r in cpu)
 assert sorted(a)==sorted(s for block in cpu for s in block['seeds'])
 return set(a)
def info(lane,name,write):
 path=main/lane/name
 tmp=tail/lane/name
 out=backup/lane/name
 out.parent.mkdir(parents=True,exist_ok=True)
 state=parent(lane)
 if state and state[1] in [name,None]:
  print(lane,name,'active, leave alone')
  return
 marker=out.with_suffix('.checked')
 if marker.is_file():
  print(lane,name,'joined previously')
  return
 meta=json.loads(path.with_suffix('.json').read_bytes())
 assert meta==json.loads(tmp.with_suffix('.json').read_bytes())
 assert meta['stage']=='confirm' and meta['sha']==doc['sha256'] and meta['lane']==lane and meta['arm']['label']==name
 assert check(tmp,meta)==set(range(cut,end))
 current=check(path,meta)
 assert current==set(range(start,start+len(current))) and max(current)<cut
 print(lane,name,len(current),'+',end-cut,'ready')
 if not write:return
 # Do not touch any running process. Prepare the new files separately and recheck
 # which program is writing, retaining the exact originals as independent files.
 files=[]
 for ext in ['.jsonl','.cpu']:
  old=path.with_suffix(ext)
  orig=out.with_suffix(ext)
  new=out.with_suffix(ext+'.combined')
  identity=old.stat()
  with new.open('wb') as dst:
   for item in [old,tmp.with_suffix(ext)]:
    with item.open('rb')as src:shutil.copyfileobj(src,dst)
   dst.flush(); os.fsync(dst.fileno())
  assert not orig.exists()
  files.append((old,orig,new,identity))
 if state!=parent(lane) or not all(file.stat().st_size==st.st_size and file.stat().st_ino==st.st_ino for file,_,_,st in files):
  print('Writer changed. No files replaced.')
  return
 for old,orig,new,_ in files:
  os.link(old,orig)
  os.replace(new,old)
 assert check(path,meta)==current|set(range(cut,end))
 marker.write_text(datetime.now(timezone.utc).isoformat(timespec='seconds')+'\n')
 print('joined',lane,name)
def run(lane):
 print('writer',lane,parent(lane),flush=True)
 if '--writer' in sys.argv:return
 for name in initials(lane):
  info(lane,name,'--join' in sys.argv)
 print(lane,'joined',len(list((backup/lane).glob('*.checked'))))
if __name__=='__main__':run(sys.argv[1])
