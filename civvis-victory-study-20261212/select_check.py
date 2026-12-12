"""Precommit unchanged policy deltas from the discovery sample to a newer main."""
from datetime import datetime,timezone
from pathlib import Path
import json,os,sys,argparse
from freshprepare import c, d, prepare, read,confirm

parser=argparse.ArgumentParser()
parser.add_argument('science')
parser.add_argument('culture')
parser.add_argument('--register',type=int)
parser.add_argument('--reason')
args=parser.parse_args()
pilot=read(d/'flag-audit.json')
vars={}
for lane, policy in [('science',args.science),('culture',args.culture)]:
 assert policy!='base' and policy!='oldWindow' and not policy.startswith('no_cold-war-before-conservation')
 assert (d/'pilot'/lane/(policy+'.jsonl')).is_file()
 row=pilot[lane][policy]
 base=set(pilot[lane]['base']['on'])
 active=set(row['on'])
 v=vars[lane]=dict(name=policy,add=sorted(active-base),drop=sorted(base-active))
 assert sorted(row['plus'])==v['add'] and sorted(row['minus'])==v['drop']
 x=prepare(lane,v,args.register is not None)
 assert x['enabled']==v['add'] and x['disabled']==v['drop'],(x,v)
 if args.register is not None:
  assert len((d/'pilot'/lane/(policy+'.jsonl')).read_text().splitlines())==48
 print('same exact field difference',lane,v,flush=True)
if args.register is not None:
 assert args.reason
 directory=d/'evidence/paired/pilot'
 index=read(directory/'index.json')
 assert len(index)==72 and all(x['games']==48 for x in index.values())
 blind=read(c/'blind-controls.json')
 assert blind['source']==c.name and args.register>=blind['n'] and args.register%blind['block']==0
 spec={k:blind[k]for k in ['stage','first','block','source']}
 spec.update(n=args.register,at=datetime.now(timezone.utc).isoformat(timespec='seconds'),variants=vars,reason=args.reason,
     test="Two-sided exact McNemar on first wins by the assigned route, threshold 0.025 per lane. Review wins by any route, survival, costs, progress and activation. All maps count. No interim decisions.")
 f=c/'registration.json'
 if f.is_file():
  spec['at']=read(f)['at']
  assert read(f)==spec
 else:
  f.write_text(json.dumps(spec,indent=1)+'\n')
 confirm(f,True)
