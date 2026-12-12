from package_study import *
from pathlib import Path
import lane_force as lf
c=Path(os.environ['C'])
assert lf.LANE_FORCE_DIR.resolve().is_relative_to((c/'source').resolve())
def profile(lane,name,plus,minus):
 folder=c/'arms'/lane/name
 folder.mkdir(exist_ok=True,parents=True)
 cmd=[str(c/'flags'),'--victory',lane,'--label',name,'--strict-arm','--arm']
 for opt,tags in [('with',plus),('without',minus)]:
  if not tags:continue
  path=folder/(opt+'.txt')
  path.write_text('\n'.join(tags)+'\n')
  cmd+=['--'+opt,str(path)]
 x=json.loads(subprocess.check_output(cmd,stderr=subprocess.PIPE))
 arm=x['reported'];assert not arm['refused']
 on=sorted(t for t,v,b in x['activation'] if v)
 fields=set(on);active=set(arm['active'])
 dump_json(folder/'arm.json',arm)
 return dict(hash=arm['hash'],on=on,report_only=sorted(active-fields),extra=sorted(fields-active),base_mismatch=sorted(t for t,v,b in x['activation'] if v!=b))
def capture():
 common=lf.parse((c/'source/deploy/live-force-on.txt').read_text())
 data={}
 prev=read(d/'flag-audit.json')
 for lane in ['science','culture']:
  plus=common+lf.additions(lf.read(lane),common)[0]
  profiles={key:profile(lane,key,force,[]) for key,force in [('base',plus),('deployment',[])]}
  old=set(prev[lane]['base']['on']);new=set(profiles['base']['on'])
  data[lane]=profiles
  print('lane',lane,'fields',len(old),len(new),'added',sorted(new-old),'lost',sorted(old-new),flush=True)
  cut=set(read(d/'arms'/lane/'pre/arm.json')['active'])-set(read(d/'arms'/lane/'post/arm.json')['active'])
  print('recovered',len(cut&new),'of',len(cut))
 dump_json(c/'flag-audit.json',data)
if __name__=='__main__':capture()
