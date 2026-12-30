import json,sys,hashlib,subprocess
from pathlib import Path
folder=Path('additional');folder.mkdir(exist_ok=True)
used={q['tag']for q in json.load(open('cases.json'))}
eligible=[];missing=[];cases=[]
for r in map(json.loads,open('current-ledger.jsonl')):
 tag=r['tag']
 if not r.get('target') or r.get('players')!=6 or r.get('map')!='Continents.lua' or '-cont'in tag or tag in used:continue
 if not ('2026-12-11'<=r['utc']<'2026-12-15' and r['difficulty']=='DIFFICULTY_DEITY' or r['utc']>'2026-12-30T17:38:50Z'):continue
 eligible.append(tag)
 p=folder/(tag+'.gz')
 if not p.exists():
  f=subprocess.run(['git','-C',sys.argv[1],'show','68058880:runs/'+tag+'/events.jsonl.gz'],capture_output=True)
  if f.returncode:
   missing.append(tag);continue
  p.write_bytes(f.stdout)
 cases.append(dict(file=str(p.resolve()),tag=tag,lane=r['target'],label='check',level=r['difficulty'],sha256=hashlib.sha256(p.read_bytes()).hexdigest()))
assert len(set(eligible))==len(eligible)
print(len(eligible),len(cases),'missing',len(missing),missing[:2])
json.dump(cases,open('extra.json','w'),indent=1)
json.dump(missing,open('missing.json','w'))

