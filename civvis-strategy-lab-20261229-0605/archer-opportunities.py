"""Find candidate engineering-only states, verify the legal offers from the host tree."""
from pathlib import Path
import os,json,collections as C,statistics as st,re,gzip
from live_status import tree_blobs
l=Path(os.environ['LAB']);ref=(l/'start-revisions.txt').read_text().splitlines()[1]
t={r['game']['row']['tag']:r['game']['row']['target'] for r in json.load(open(l/'cohort.json'))}
root=l/'archer-boards';root.mkdir(exist_ok=True);cases=[];archers={f"UNIT_{u.upper()}" for u,s in json.load(open('data/units.json')).items() if s.get('upgrade_to')=='crossbowman'}
def eligible(raw):
 k=set(raw['techs'])
 return len(k)>=8 and {'writing','archery','engineering'}<=k and not {'iron_working','machinery'}&k
def paths():
 for p in sorted((l/'turns').glob('*.json')):
  if any(eligible(r[0]) for r in json.load(p.open()).values()):yield 'runs/'+p.stem+'/events.jsonl.gz'
for name,blob in tree_blobs(Path.cwd(),ref,list(paths())):
 tag=name.split('/')[1];raw=gzip.decompress(blob);seen=set();count=0
 for line in raw.splitlines():
  if b'"kind":"state"' not in line and b'"kind": "state"' not in line:continue
  b=json.loads(line);n=b['turn']
  if n in seen:continue
  seen.add(n)
  if b.get('terminal_snapshot') or not eligible(dict(techs=[x[5:].lower() for x in b['techs']])):continue
  u=[y['kind'] for y in b['units'] if y['kind'] in archers];num=len(u)
  m=next((w for w in b.get('research_tree',[]) if w['t']=='TECH_MACHINERY'),{})
  appr='TECH_APPRENTICESHIP' in b['techs']
  if num<2 or num>=3 and appr:continue
  missing=[z for z in m.get('requires',[]) if z not in b['techs']]
  cases.append(dict(tag=tag,t=n,frame=b.get('frame'),lane=t[tag],n=num,appr=appr,missing=missing,offered=m.get('can_research'),current=b.get('research'),archers=u,hostiles=len(b['hostiles']),science=b['science']))
  count+=1
 if count:
  folder=root/tag;folder.mkdir(exist_ok=True);(folder/'events.jsonl').write_bytes(raw)
(l/'archer-opportunities.json').write_text(json.dumps(cases,indent=1)+'\n')
print('frames',len(cases),'games',len(set(r['tag'] for r in cases)),'genuine research windows',sum(not r['current'] for r in cases),'known unavailable',sum(r['offered']==False for r in cases))
print(C.Counter((r['lane'],r['n']==2) for r in cases if not r['current']))
for g in sorted(set(e['tag'] for e in cases)):
 q=[e for e in cases if e['tag']==g];print(g,len(q),[e['t'] for e in q if not e['current']][:11])
