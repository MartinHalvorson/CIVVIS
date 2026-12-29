from pairs import LAB,digest
import json,sys
from pathlib import Path
r=LAB/'plots-logs';r.mkdir(exist_ok=True)
cases={}
for label in sys.argv[1:]:
 for q in json.loads((LAB/('plots-'+label+'.json')).read_text()):
  tag=q['tag'];assert tag not in cases
  f=LAB/'plots-source'/(tag+'.gz')
  if not f.exists():f=next((LAB/'history-replay').glob('*--'+tag+'.gz'))
  assert digest(f)==q['source']
  p=r/(q['lane']+'--'+tag+'.gz')
  if not p.exists():p.symlink_to(f)
  assert p.samefile(f) and p.is_symlink()
  cases[tag]=dict(tag=tag,label=label,lane=q['lane'],file=str(p),source=q['source'])
(r/'cases.json').write_text(json.dumps(cases,indent=1)+'\n')
s=(LAB/'history-replay.py').read_text()
s=s.replace("elif tag=='wall':","elif tag=='plot':\n extra=read(LAB/'plots-logs/cases.json');cases=set(extra);lanes={k:q['lane']for k,q in extra.items()}\nelif tag=='wall':").replace('def path(k):return book/',"def path(k):return (LAB/'plots-logs')/").replace('last_turn=1000','last_turn=74')
(LAB/'plot-replay.py').write_text(s)
print(len(cases))
