"""Check which games actually issue unique Archer claims and what the held count then says."""
from pairs import LAB,digest
import collections as C,json,sys,re,statistics as S
def read(p):return json.loads(p.read_text())
q=re.compile(r'^t([0-9]+) p([0-9]+) Military An Archer for the opening in (.*?) \| outgunned-seat-opens-armed: ([0-9]+) of ([0-9]+) shooters held, ready in ([0-9]+) turns')
def scan(p):
 meta=read(p/'manifest.json')
 doc=read(p/'results.json');assert digest(p/'proof.json')==doc['proof_hash']
 data=read(p/'proof.json');assert len(data)==meta['n']
 civ=meta['options'][-1];out=[]
 for r in data:
  s=r['seed'];assert r['civ']==civ
  arm=[];jpaths=[]
  for side in ['base','test']:
   f,=p.glob(f'{side}-*.jsonl.journal.{s}.txt');jpaths.append(f)
   claims=[]
   for row in f.open():
    m=q.match(row)
    if not m:continue
    t,pid,c,h,goal,eta=m.groups()
    assert int(pid)==r['seat'] and 20<=int(t)<=60 and int(h)<int(goal),(s,m.groups())
    claims.append(dict(t=int(t),city=c,held=int(h),eta=int(eta)))
   arm.append(claims)
  same=digest(jpaths[0])==digest(jpaths[1])
  assert same==r['journals_equal']
  if civ=='Rome':assert same and not r['changes'] and arm[0]==arm[1]
  else:
   assert not arm[0],(s,arm[0])
   if not same:
    assert r['first_difference'][1] and q.match(r['first_difference'][1]),(s,r['first_difference'])
    assert arm[1]
  c=arm[1]
  out.append(dict(seed=s,civ=civ,seat=r['seat'],lane=r['lane'],wins=r['win'],new=c,base=arm[0],changed=bool(r['changes']),unique=len({(u['t'],u['city'])for u in c}),turns=len({u['t']for u in c}),hashes=list(map(digest,jpaths))))
 (p/'claims.json').write_text(json.dumps(out,indent=1)+'\n')
 fires=[u for u in out if u['new']]
 print(p.name,len(fires),'games with claims,',sum(o['changed']for o in out),'changed.',sum(len(o['new'])for o in fires),'claims,',sum(o['unique']for o in fires),'distinct city turns')
 if fires:
  print('   First turn',S.median(a['new'][0]['t']for a in fires),'held',C.Counter(a['new'][0]['held']for a in fires),'ETA',S.median(a['new'][0]['eta']for a in fires),'median turns',S.median(a['turns']for a in fires))
for label in sys.argv[1:]:scan(LAB/label)
