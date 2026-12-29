from live_status import tree_blobs
from pairs import LAB,digest
import gzip,os,json,collections as C
from pathlib import Path
ref=(LAB/'start-revisions.txt').read_text().splitlines()[1]
a=json.load((LAB/'uu-records.json').open());r=LAB/'uu-host';r.mkdir(exist_ok=True)
games=[]
for civ in ['MAYA','NUBIA']:
 g=[k for k in a if k['difficulty']=='DIFFICULTY_DEITY' and k['players']==6 and k['civ'].endswith(civ) and k['turns']>=60 and '-cont' not in k['tag'] and k['map']=='Continents.lua']
 assert len(g)>=4
 keys=['runs/'+k['tag']+'/events.jsonl.gz' for k in sorted(g,key=lambda v:v['utc'],reverse=True)[:7] if not (r/(k['tag']+'.gz')).exists()]
 for name,b in tree_blobs(Path.cwd(),ref,keys):
  (r/(name.split('/')[1]+'.gz')).write_bytes(b)
 for k in sorted(g,key=lambda v:v['utc'],reverse=True)[:7]:
  p=r/(k['tag']+'.gz')
  if not p.exists():continue
  ticks={};found=[];offers=C.Counter()
  with gzip.open(p) as f:
   for line in f:
    if b'"kind": "state"' not in line and b'"kind":"state"' not in line:continue
    b=json.loads(line);t=b['turn']
    if t>60:break
    if b.get('terminal_snapshot') or t in ticks:continue
    ticks[t]=b.get('frame',0)
    if t<20:continue
    for u in b['units']:
     if ('ARCHER' in u['kind'] or 'HUL' in u['kind'] or 'PITATI' in u['kind']):found.append((t,u['kind']))
    for c in b['cities']:
     for z in c.get('buildable',[]):
      if any(q in str(z) for q in ['ARCHER','HUL','PITATI']):offers[str(z)[:72]]+=1
  if not (ticks and min(ticks)<=3 and max(ticks)==60 and len([t for t in ticks if t>=20])==41):continue
  print(k['tag'],k['target'],civ,found[:1],sum(offers.values()),list(offers)[:1])
  games.append(dict(tag=k['tag'],lane=k['target'],civ=civ,first=found[:1],opening=digest(p)))
  if sum(i['civ']==civ for i in games)>=4:break
(r/'manifest.json').write_text(json.dumps(games,indent=1))
