from package_study import out,canon,dump_json,read,d,full,compress
from legacyrun import samples,root,bins,specs,scheduled
from pathlib import Path
import subprocess as sp,json
def flags(version,s):
 b=root/'six_flags' if version in ('pinned','saved') else (root if version=='old' else d)/'flags'
 q=json.loads(sp.check_output([str(b)]+s['cmd'][1:]+['--arm'],stderr=sp.PIPE))
 arm=s['arm'].copy()
 if version=='old':del arm['active']
 assert q['reported']==arm
 return dict(sha=full(b),on=sorted(t for t,x,y in q['activation']if x),base_mismatch=sorted(t for t,x,y in q['activation']if x!=y))
def pack(campus=False):
 dest=out/'replica'
 allinfo={}
 bins['pinned']=root/'six'
 bins['saved']=root/'cross'
 for sample,(first,n) in samples.items():
  extra=[('modern','without18')]+([('modern','deployed')] if sample=='replication2'else [])
  if campus:extra.extend(('modern','subset18-'+str(i))for i in range(1,7))
  for version,name in scheduled(sample)+extra+[(a,v) for a in ('pinned','saved') for v in ('before','after','add18')]:
   s=specs(version,name)
   assert full(bins[version])==s['sha']
   p=dest/version/name
   p.mkdir(parents=True,exist_ok=True)
   s.update(probe=flags(version,s))
   cmd=s['cmd']
   for flag in ('--with','--without'):
    if flag in cmd:
     ix=cmd.index(flag)+1
     src=Path(cmd[ix]);dst=p/src.name
     dst.write_bytes(src.read_bytes())
     cmd[ix]=str(dst.relative_to(out))
   cmd[0]='science_race'
   dump_json(p/'arm.json',s)
   path=root/sample/version/(name+'.jsonl')
   data=[json.loads(line)for line in path.open()]
   assert len(data)==n and {r['seed']for r in data}==set(range(first,first+n))
   assert all(r['arm']['hash']==s['arm']['hash'] and r['commit']==s['commit']for r in data)
   dst=p/(sample+'.jsonl')
   with dst.open('w')as f:
    for r in sorted(data,key=lambda row:row['seed']):
     row=compress(r)
     if '75'in r['marks']:row['marks']['75']=[r['marks']['75'][0]]
     print(canon(row),file=f)
   allinfo['/'.join((version,name))+'/'+sample]=dict(games=n,first=first,hash=s['arm']['hash'],sha256=full(dst))
 checks=[]
 for label in ('before','after'):
  q=read(root/('restore-replay-'+label+'.jsonl'))
  got=compress(q)
  expected=next(json.loads(r)for r in (dest/'modern'/label/'replication.jsonl').open()if json.loads(r)['seed']==q['seed'])
  assert got['trajectory_sha256']==expected['trajectory_sha256']
  replay=compress(read(root/('load-replay-'+label+'.jsonl')))
  assert replay['trajectory_sha256']==got['trajectory_sha256']
  checks.append(dict(label=label,seed=q['seed'],arm=q['arm'],trajectory_sha256=got['trajectory_sha256'],roundtrip_sha256=replay['trajectory_sha256']))
 dump_json(dest/'untouched.json',checks)
 dump_json(dest/'index.json',allinfo)
if __name__=='__main__':
 import sys
 pack('--campus' in sys.argv)
