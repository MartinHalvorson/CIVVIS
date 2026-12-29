"""Read host-visible upgrade quotes and verified receipts. One first frame per turn."""
from pathlib import Path
from pairs import LAB
from repairs_native import dis,xy
from live_status import tree_blobs
import io,gzip,json,collections as C,sys,re
ref=(LAB/'start-revisions.txt').read_text().splitlines()[1]
rules=json.load(open('data/units.json'))
root=LAB/'stack-survey';root.mkdir(exist_ok=True)
def read(p):return json.loads(p.read_text())
games={x['game']['row']['tag']:x['game']['row']['target'] for x in read(LAB/'cohort.json') if (LAB/'turns'/(x['game']['row']['tag']+'.json')).exists()}
pasts=read(LAB/'city-drops.json')
def unitspec(u):
 k=u.removeprefix('UNIT_').lower()
 if k in rules:return rules[k]
 alt=rules.get(k.partition('_')[-1],{})
 return alt if alt.get('unique_to') else {}
def run(tag,lines):
 w=74;seen=set();hist=[]
 for line in lines:
  if b'"kind": "tiles"' in line or b'"kind":"tiles"' in line:
   if not seen:w=json.loads(line).get('width',w)
   continue
  if b'"kind": "state"' not in line and b'"kind":"state"' not in line:continue
  v=json.loads(line);t=v['turn']
  if t in seen or v.get('terminal_snapshot'):continue
  seen.add(t)
  sites={xy(c):c for c in v['cities']}
  units=C.defaultdict(list)
  for u in v['units']:
   if xy(u) not in sites or u.get('combat',0)<=0 or u.get('embarked') or u.get('class','').endswith(('AIR_FIGHTER','AIR_BOMBER')):continue
   units[xy(u)].append(u)
  for at,us in units.items():
   if not any(u.get('ranged',0)>0 for u in us):continue
   melee=[u for u in us if u.get('ranged',0)==0 and not u.get('class','').endswith(('RECON', 'NAVAL_MELEE'))]
   if not melee:continue
   city=sites[at];hp=city['max_damage']-city['damage'];whp=city['max_wall_damage']-city['wall_damage']
   cond=whp<=25 if city['max_wall_damage'] else hp<=120
   atwar={p['player'] for p in v.get('rivals',[]) if p.get('at_war')}
   enemies=[u for u in v.get('hostiles',[]) if u.get('player') in atwar]+[dict(u,player=p['player']) for p in v.get('rivals',[]) if p['player'] in atwar for u in p.get('units',[])]
   close=sorted(set((u['player'],u['kind'],xy(u)) for u in enemies if u.get('combat',0)>0 and not u.get('ranged',0) and dis(xy(u),at,w)<=2))
   def strength(u):
    bonus=0.5 if 'POLICY_NATIONAL_IDENTITY' in v['policies'] else 1
    return u['combat']-bonus*10*((100-u['hp'])*256//100)/256
   def unit(u):return {k:u.get(k) for k in ['id','kind','class','moves','combat','ranged','hp','formation']}|dict(strength=strength(u))
   ar=max(us,key=lambda u:(u.get('ranged',0),u['hp'],-u['id']))
   g=max(melee,key=lambda u:(u['combat'],u['hp'],-u['id']))
   better=max(melee,key=strength)
   gap=g['combat']-ar['combat'];real=strength(better)-strength(ar)
   hist.append(dict(tag=tag,t=t,name=city['name'],hp=hp,walls=whp,defense=city['defense'],cond=cond,close=close,nominal=gap,health_gap=real,archer=unit(ar),guard=unit(g),fit=unit(better),diff=(gap>=8)!=(real>=8) or (real>=8 and better['id']!=g['id'])))
 (root/(tag+'.json')).write_text(json.dumps(hist,indent=1)+'\n')
missing=[]
for k in games:
 if (root/(k+'.json')).exists():continue
 p=next((LAB/'history-replay').glob('*--'+k+'.gz'),None)
 if p:
  with gzip.open(p) as f:run(k,f)
 else:missing.append('runs/'+k+'/events.jsonl.gz')
if missing:
 for name,b in tree_blobs(Path.cwd(),ref,missing):
  with gzip.GzipFile(fileobj=io.BytesIO(b)) as f:run(name.split('/')[1],f)
r=[x for k in games for x in read(root/(k+'.json'))]
for a in [r,[x for x in r if x['cond']],[x for x in r if x['cond']and x['close']]]:
 print(len(a),sum(x['nominal']>=8 for x in a),sum(x['health_gap']>=8 for x in a),sum(x['diff']for x in a))
for x in a:
 if x['diff']:print(x['tag'],x['t'],x['name'],x['nominal'],x['health_gap'])
