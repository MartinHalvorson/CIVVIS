from run_orders import *
def compare_fixed(q,explain):
 tag=q['tag'];label='out-fixed' if explain else 'brief-fixed'
 if (Path(label)/(tag+'.jsonl.gz')).exists():out=load(label,q)
 else:out=run('fixed',label,q,explain=explain)
 old=load('out-selected',q)
 assert len(old)==len(out) and flags(label,q)==flags('out-selected',q)
 if not explain:
  assert out==load('out-fixed',q)
  return
 ds=[]
 for u,v in zip(old,out,strict=True):
  assert u[:3]==v[:3]
  if u!=v:ds.append(dict(tag=tag,idx=u[0],turn=u[1],frame=u[2],drop=[x for x in u[-1] if x not in v[-1]],add=[x for x in v[-1] if x not in u[-1]]))
 return len(out),ds
if __name__=='__main__':
 selected=set(json.load(open('damaged-plants.json')))
 rows=[];changes=[];n=0
 for q in sorted(cases,key=lambda c:(c['tag']not in selected,not c['tag'].endswith('033921Z'))):
  frames,d=compare_fixed(q,True);n+=frames
  rows.append(dict(tag=q['tag'],frames=frames,damage=q['tag']in selected,changed=len(d)))
  changes+=d
  if d:compare_fixed(q,False)
  if d or len(rows)==len(selected) or len(rows)%10==0:print(len(rows),n,len(changes),q['tag'],str(d)[:190],flush=True)
  Path('plant-delta.json').write_text(json.dumps(dict(count=n,rows=rows,changes=changes)))
 print(len(rows),n,len(changes),len({x['tag']for x in changes}))
