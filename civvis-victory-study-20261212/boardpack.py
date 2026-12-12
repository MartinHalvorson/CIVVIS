from package_study import *
from boards import get_profiles,groups
import shutil
def board_row(r,n):
 data=r['profile'][n]
 o=data['orders']
 a=data['actions']
 marker=r['marker']
 changed=o.get('plus',[])+o.get('minus',[])
 kinds=sorted({q['kind']for q in changed})
 research=set('civic research'.split())
 city=set('city city_focus produce produce_next buy purchase buy_plot'.split())
 policy=set('government policy_deck governor_appoint governor_assign governor_promote gp_recruit dedication'.split())
 # Treat combat policies and nonbinding previews as separate from concrete orders.
 real=set(kinds)-{'combat_policy','preview'}
 strategic=real&(city|policy|research|{'museum_swap','writing_evacuation'})
 def verbs(side,group):
  return " ".join(sorted(str(q.get("verb") or "-") for q in o.get(side,[])if q["kind"] in group))
 work={"produce","produce_next"}
 return dict(**{k:marker.get(k,'') for k in ('government','slots','conservation','cold','humanism','engineering')},before_choice=verbs("minus",research),after_choice=verbs("plus",research),before_build=verbs("minus",work),after_build=verbs("plus",work),lane=r['source']['lane'],game=r['source']['tag'],marker=marker['name'],line=marker['line'],turn=marker['turn'],arm=n,orders_hash=o['ordered_hash'],total=o['total'],changed=int(o['changed']),reordered_only=int(not o['eq'] and not o['changed']),actions_changed=int(a['changed']),concrete=int(bool(real)),strategic=int(bool(strategic)),queue=int(bool(real&city)),choice=int(bool(real&research)),cards=int('policy_deck'in real),kinds=' '.join(kinds))
def get_all(root=d/'boards'):
 return [r for p in sorted(root.glob('*.json'))for r in read(p)]
def show(root=d/'boards'):
 data=get_all(root)
 for lane in groups:
  armrows=[r for r in data if r['source']['lane']==lane]
  print(lane,len({r['source']['tag']for r in armrows}),len(armrows),'distinct boards')
  for n in get_profiles(lane)+['repeat']:
   sub=[board_row(r,n)for r in armrows if n in r['profile']]
   if not sub: continue
   keys=['changed','concrete','strategic','queue','choice','cards']
   print(n,len(sub),*(sum(r[k]for r in sub)for k in keys),len(set(r['game']for r in sub if r['concrete'])))
def packboards():
 selected=read(d/'board-selection.json')
 data=get_all()
 context=read(d/'board-context.json')
 assert len(data)==sum(len(rows)for rows in context.values())==405
 for r in data:
  marker=context[r['source']['tag']][str(r['marker']['line'])]
  assert all(marker[k]==v for k,v in r['marker'].items())
  r['marker']=marker
 assert {r['source']['tag']for r in data}=={r['tag']for r in selected}
 assert len(set(r['build']for r in data))==1
 builds=sorted(set(r['build']for r in data))
 seen=set()
 rows=[]
 for r in data:
  lane=r['source']['lane']
  assert r['source']in selected
  assert set(get_profiles(lane))<=set(r['profile'])
  key=(r['source']['tag'],r['marker']['turn'])
  assert key not in seen
  seen.add(key)
  for n in r['profile']:
   row=board_row(r,n)
   rows.append(row)
   if n!='repeat':
    folder=out/'arms'/lane/n
    src=d/'arms'/lane/n
    folder.mkdir(parents=True,exist_ok=True)
    for f in src.glob('*.txt'):
     if (folder/f.name).exists():assert (folder/f.name).read_bytes()==f.read_bytes()
     else:shutil.copyfile(f,folder/f.name)
    dest=folder/'arm.json'
    if dest.exists():assert read(dest)==read(src/'arm.json')
    else:shutil.copyfile(src/'arm.json',dest)
 dump_csv(out/'boards.csv',rows)
 dump_json(out/'board-selection.json',selected)
 dump_json(out/'decider.json',dict(sha256=builds[0],commit='342f7659d859f774d910b0930709efd7103586d5'))
 from board_export import project
 project()
 print(len(seen),'boards',len(rows),'one-shot decider commands')
if __name__=='__main__':
 if sys.argv[1:]==['pack']:packboards()
 elif sys.argv[1:]:show(d/sys.argv[1])
 else:show()
