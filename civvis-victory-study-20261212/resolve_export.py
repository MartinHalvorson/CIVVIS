from package_study import *
import shutil
c=Path(os.environ['C'])
origin=c/'cli-tests'/sys.argv[1]
folder=out/'arms'/c.name
for lane in ['science','culture']:
 data=read(c/'arms'/lane/'resolution.json')
 plan=read(origin/(lane+'.json'))
 for role in ['pre','middle','post','full','base']:
  src=origin/lane/role
  dest=folder/lane/('resolved'if role=='full'else role)
  dest.mkdir(exist_ok=True,parents=True)
  for f in ['arm.json','with.txt','without.txt']:
   path=src/f
   target=dest/f
   if path.is_file():
    if f=='arm.json':
     man=read(path)
     assert man['hash']==plan['hashes'][role]
     if role=='full':man['label']='resolved'
     if target.exists():assert man==read(target)
     else:dump_json(target,man)
    elif target.exists():assert target.read_bytes()==path.read_bytes()
    else:shutil.copyfile(path,target)
   else:assert not target.exists()
 dump_json(folder/lane/'resolution.json',dict(fields=data,plan=plan))
 print(lane,c.name[:10],plan['already_present'],len(plan['missing']))
