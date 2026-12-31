from pathlib import Path
import json, subprocess, hashlib,sys
ledger='d5a06633'
repo=sys.argv[1]
def read(tag,file):
 return subprocess.check_output(['git','-C',repo,'show',ledger+':runs/'+tag+'/'+file],stderr=subprocess.DEVNULL)
cases=[];missing=[]
for r in map(json.loads,open("ledger.jsonl")):
 t=r['tag']
 if not ('2026-12-01'<=r['utc']<'2026-12-31' and r.get('target')=='science' and r.get('players')==6 and r.get('map')=='Continents.lua' and r.get('difficulty')=='DIFFICULTY_DEITY' and '-cont' not in t):continue
 data=dict(tag=t,group='dev' if r['utc']>='2026-12-11' else 'check',date=r['utc'],turns=r.get('turns'),outcome=r.get('outcome'),victory=r.get('victory'),civ=r.get('civ'),lane='science')
 log=Path(t+'.gz');meta=Path(t+'.json')
 try:
  if not log.exists():log.write_bytes(read(t,'events.jsonl.gz'))
  if not meta.exists():meta.write_bytes(read(t,'summary.json'))
 except subprocess.CalledProcessError:missing.append(t);continue
 s=json.loads(meta.read_text())
 assert s["victory_target"]=="science"and s["speed"]=="GAMESPEED_ONLINE"
 data.update(file=log.name,sha=hashlib.sha256(log.read_bytes()).hexdigest(),revision=s.get('decider_revisions',[]),genes=[v for v in s.get('genome_treatments',{}).get('treatments',[])if v in ['chemistry-before-the-rocket','science-victory-drive','power-the-laboratory-2','campus-building-claims-the-queue']],dip=s['seat'].get('victories',{}).get('diplomatic'))
 cases.append(data)
 if len(cases)%25==0:print(len(cases),t,flush=True)
assert len(set(x['tag']for x in cases))==len(cases)
print(len(cases),'check',sum(r['group']=='check' for r in cases),'missing',len(missing))
Path('cases.json').write_text(json.dumps(cases,indent=1));Path('missing.json').write_text(json.dumps(missing))
