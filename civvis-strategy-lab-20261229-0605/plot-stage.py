from pairs import LAB,digest
from pathlib import Path
from live_status import tree_blobs
import live_loss_audit as audit,json,os,sys
p=LAB/'plots-source';p.mkdir(exist_ok=True)
ref=(LAB/'start-revisions.txt').read_text().splitlines()[1]
a=[json.loads(l)for l in (LAB/'ledger-start.jsonl').open()]
z=audit.select(a,'continents',audit.live.level("DIFFICULTY_DEITY"),'2026-12-15',[])
y=[k['row']for k in z if k['row']['utc'][:10]<'2026-12-23' and k['row']['turns']>=90 and '-cont' not in k['row']['tag']]
assert len(y)==len(set(v['tag']for v in y))==64
assert not(set(v['tag']for v in y)&set(v['tag']for v in json.loads((LAB/'plots-study.json').read_text())))
keys=['runs/'+k['tag']+'/events.jsonl.gz'for k in y if not(p/(k['tag']+'.gz')).exists()]
if keys:
 for name,b in tree_blobs(Path.cwd(),ref,keys):
  (p/(name.split('/')[1]+'.gz')).write_bytes(b)
rows=[]
for k in y:
 f=p/(k['tag']+'.gz')
 if not f.exists():
  print('absent',k['tag']);continue
 rows.append(dict(tag=k['tag'],lane=k['target'],file=str(f),sha256=digest(f),civ=k['civ']))
print(len(rows),len(set(r['sha256'] for r in rows)))
(LAB/'plots-holdout-games.json').write_text(json.dumps(rows,indent=1)+'\n')
