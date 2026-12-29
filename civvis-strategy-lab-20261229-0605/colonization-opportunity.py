"""Which new one-turn cards persisted beyond the bill?"""
from pairs import LAB,digest
from pathlib import Path
import json,collections as C,gzip
def read(p):return json.loads(p.read_text())
C0='POLICY_COLONIZATION';U='POLICY_URBAN_PLANNING';ST='UNIT_SETTLER'
cases=read(LAB/'plots-logs/cases.json')
ref=digest(LAB/'tested-bins/plot/civvis_orders')
records=[]
for group in ['study','holdout']:
 for row in read(LAB/f'settle-opening-{group}.json'):
  k=row['tag'];replay=read(LAB/'history-replay/plot'/(k+'-1.json'))
  assert replay['inputs']['exe']==ref and not replay['game']['trouble']
  for q in row['policy']:
   if q['case']!='last' or q['old'] or not q['stable']:continue
   t=q['t'];cid=q['a'][0][0];p=Path(cases[k]['file'])
   assert digest(p)==replay['inputs']['sha256']
   suggestions=[x[1].split(',')for turn,f,cmd in replay['game']['decisions'] if turn==t for x in cmd if x[0]=='policy_deck']
   if not q['new'] and not any(C0 in s for s in suggestions):continue
   first={};last={}
   with gzip.open(p) as fh:
    for l in fh:
     if b'"kind":"state"' not in l and b'"kind": "state"' not in l:continue
     a=json.loads(l);u=a['turn']
     if u<t:continue
     if u>t+16:break
     first.setdefault(u,a);last[u]=a
     if u>t and C0 not in a['policies']:break
   x=first[t];z=next(d for d in x['cities']if d['id']==cid);next_units=[u for u in first[t+1]['units']if u['kind']==ST and (u['x'],u['y'])==(z['x'],z['y'])and u['id']not in {q['id']for q in x['units']}]
   held=[u for u in last if C0 in last[u]['policies']]
   idle=[u for u in held if not any(c.get('producing')==ST for c in last[u]['cities'])]
   econ=[u for u in idle if U in last[u].get('available_policies',[]) and U not in last[u]['policies']]
   details=dict(game=k,group=group,lane=row['lane'],t=t,city=z['name'],n=len(x['cities']),quote=z['production_turns'],work=z['production_progress'],new=q['new'],nextunit=bool(next_units),old=q['old_names'],deck=q['new_names'],options=x.get('available_policies',[]),proposed=suggestions,held=held,idle=idle,cities=sum(len(last[u]['cities'])for u in econ))
   print(k[-14:],t,z['name'],q['new'],bool(next_units),len(held),len(idle),details['cities'],[w[7:]for w in q['old_names'] if w not in q['new_names']],[[w[7:] for w in s]for s in suggestions]);records.append(details)
(LAB/'colonization-opportunity.json').write_text(json.dumps(records,indent=1)+'\n')
