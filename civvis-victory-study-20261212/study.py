from compare import *
import time, hashlib, subprocess as sp
from dataclasses import dataclass,field
from functools import lru_cache
orig=Path.cwd()
binary=Path(os.environ.get("RACE", str(d/'race')))
base_sha='342f7659d859f774d910b0930709efd7103586d5'
seed0=121288000
seeds={'pilot':seed0,'confirm':121300000,'all':121400000,'immortal':121500000,'replica':121600000,'validate':121700000}
refs={'science':('20261127T075243','20261128T132056'),'culture':('20261128T011330','20261128T030518')}
def target(lane):
 return list(map(load_old,refs[lane]))
def dropped(lane):
 a,b=target(lane)
 return eff(a)-eff(b)
def depl(rev):return set(json.loads(ls.show(repo,rev,'docs/gene_ledger.json'))['rules']['deployment_genome'])
held=depl('28d24b3ee1^')-depl('28d24b3ee1')
def read(name):return json.loads((d/'live'/name).read_bytes())
@lru_cache(maxsize=1)
def sha():return hashlib.sha256(binary.read_bytes()).hexdigest()
def digest(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def write(path,t):
 if path.exists():assert path.read_text()==t,f"mismatched {path}"
 else:path.write_text(t)
@dataclass
class Arm:
 lane:str
 name:str
 add:tuple=()
 remove:tuple=()
 override:list|None=None
 hold:list=field(default_factory=list)
 def __post_init__(self):
  self.path=d/'arms'/self.lane/self.name
  self.path.mkdir(parents=True,exist_ok=True)
  plus=[t for t in (self.override if self.override is not None else now(self.lane)) if t not in self.remove]
  plus.extend(sorted(set(self.add)-set(plus)))
  minus=sorted((set(self.remove)&defaults)|set(self.hold))
  assert not set(minus)&set(plus) and not (set(plus)|set(minus))-set(reg)
  self.cmd=[str(binary),'--victory',self.lane,'--label',self.name,'--strict-arm']
  for flag,vals in [('with',plus),('without',minus)]:
   if vals:
    p=self.path/(flag+'.txt')
    write(p,'\n'.join(vals)+'\n')
    self.cmd+=['--'+flag,str(p)]
  arm=json.loads(sp.check_output(self.cmd+['--arm'],stderr=sp.PIPE))
  assert len(arm['active'])==arm['treatments'] and not arm['refused']
  self.active=set(arm['active']);self.arm=arm
  write(self.path/'arm.json',json.dumps(arm,indent=2)+'\n')
  self.hash=arm['hash']
def historical(lane,name,s):
 ids=eff(s)
 forced=s['genome_treatments']['forced']
 extra=[t for t in s['genome_treatments']['treatments'] if t not in defaults and t not in forced]
 a=Arm(lane,name,override=extra+[t for t in forced if t in ids],hold=list(defaults-ids))
 if a.active!=ids:print(lane,name,'historical differs: missing',sorted(ids-a.active),'extra',sorted(a.active-ids),flush=True)
 return a
@lru_cache(maxsize=None)
def make(lane,name):
 if name=='base':return Arm(lane,name)
 base=make(lane,'base').active
 p,q=target(lane)
 diff=dropped(lane)
 missing=diff-base
 if name=='pre':return historical(lane,name,p)
 if name=='post':return historical(lane,name,q)
 if name=='middle':return historical(lane,name,load_old('20261128T'+('023758'if lane=='science'else '021336')))
 if name=='dayPre':return historical(lane,name,load_old('20261128T005129')if lane=='science'else p)
 if name=='dayPost':return historical(lane,name,load_old('20261128T035625')if lane=='science'else q)
 if name in ['legacyArts','culturePair','rotation','allFields','laneFields','quietFields','positiveFields'] or name.startswith('seat_'):
  pool=json.loads((d/'selection.json').read_bytes())
  baseline=json.loads((d/'flag-audit.json').read_bytes())[lane]['base']
  chosen={r['tag']for r in pool if 'Any' in r['groups'] and (name!='laneFields' or set(r['groups'])&{'Nov12','Nov28',lane.title()})}
  desired=chosen-set(baseline['on'])
  if name=='culturePair':desired={'culture-denial-heist','culture-seat-monuments-2'}
  if name=='legacyArts':
   desired={'culture-denial-heist','culture-seat-monuments-2','culture-keeps-every-border-open','band-plays-the-stage-at-hand','culture-seat-fills-its-district-slots'}
  if name=='rotation':
   import csv
   raw=next(r['removed']for r in csv.DictReader((d/'evidence/rotation.csv').open())if r['commit']=='8ffc039e81')
   desired=set(raw.split())-set(baseline['on'])
   assert len(desired)==27
  if name=='quietFields':desired &= set(baseline['report_only'])
  if name=='positiveFields':desired={r['tag']for r in pool if r['tag']in desired and r['mean']>0 and r['adjusted']>0 and r['z']>0.5}
  if name.startswith('seat_'):desired=set(name[5:].split('+'))
  assert len(set(lf.family(q)for q in desired))==len(desired)
  rem={t for t in (set(now(lane))|defaults|base) if t not in desired and lf.family(t)in {lf.family(q)for q in desired}}
  return Arm(lane,name,add=tuple(sorted(desired)),remove=tuple(sorted(rem)))
 if name=='support':
  return Arm(lane,name,remove=('builders-cover-the-worked-backlog','builders-improve-the-worked-for-production','scout-first-opening','deterrence-trusts-a-friend','naval-recon-2','naval-recon'))
 if name=='risk':
  return Arm(lane,name,remove=('culture-defense-theater','culture-defense-theater-2','open-city-is-the-objective','medina-quarter-houses-the-districts','chop-for-expansion','plaza-in-the-district-list','denial-outranks-expansion','neighborhood-houses-the-capped-city'))
 if name=='noRanked':return Arm(lane,name,remove=(d/'block42.txt').read_text().split())
 if name=='ranked':return Arm(lane,name,add=(d/'block42.txt').read_text().split())
 if name=='without18':
  assert lane=='science'
  extras=set((d/'legacy/add18.txt').read_text().split())-set((d/'legacy/after.txt').read_text().split())
  assert len(extras)==18
  return Arm(lane,name,remove=tuple(sorted(extras)))
 if name in ('shortFaith','shortSite','recoverFaith','withoutFaith'):
  assert lane=='culture'
  faith=['culture-faith-site-per-theater-3','culture-faith-opens-at-the-theaters','culture-faith-braves-the-barbarians']
  if name=='withoutFaith':return Arm(lane,name,remove=tuple(faith))
  original=make(lane,'cohortRecover' if name=='recoverFaith' else 'cohort290')
  extra=faith[:1] if name=='shortSite' else faith
  force=(original.path/'with.txt').read_text().split()
  hold=set((original.path/'without.txt').read_text().split())
  return Arm(lane,name,override=force,add=tuple(extra),hold=sorted(hold-set(extra)))
 if name=='cohortRecover':
  assert lane=='culture'
  on=json.loads((d/'flag-audit.json').read_bytes())[lane]
  wanted=diff & (set(on['base']['on'])-set(on['cohort290']['on']))
  assert len(wanted)==123
  short=make(lane,'cohort290')
  force=(short.path/'with.txt').read_text().split()
  hold=set((short.path/'without.txt').read_text().split())
  return Arm(lane,name,override=force,add=tuple(sorted(wanted)),remove=('siege-is-progress-2',),hold=sorted(hold-wanted))
 if name=='cohort290':
  return historical(lane,name,read('civvis-t11-20261210T073301Z'))
 if name=='firstReview':
  return Arm(lane,name,add=(depl('fa29ddc336^')-depl('fa29ddc336'))-base-{'strategic-wonders'})
 if name=='noFirstReview':
  return Arm(lane,name,remove=(depl('fa29ddc336^')-depl('fa29ddc336'))&base)
 if name=='trim':return Arm(lane,name,remove=('plaza-in-the-district-list','denial-outranks-expansion','chop-for-expansion','neighborhood-houses-the-capped-city','culture-defense-theater-2'))
 if name=='trimEcon':return Arm(lane,name,remove=('plaza-in-the-district-list','denial-outranks-expansion','chop-for-expansion','neighborhood-houses-the-capped-city'))
 if name=='oldWindow':return Arm(lane,name,add=('culture-cold-war-window',),remove=('cold-war-before-conservation','cold-war-then-heritage'))
 if name=='earlyArts':return Arm(lane,name,add=('culture-seat-fills-its-district-slots','culture-seat-monuments-2','culture-denial-heist','band-plays-the-stage-at-hand'))
 if name=='artsWithoutV2':return Arm(lane,name,add=('culture-seat-fills-its-district-slots','culture-denial-heist','band-plays-the-stage-at-hand'))
 if name=='exWinners':return Arm(lane,name,add=('district-coverage-2','government-capacity-fallback','early-archers','science-victory-drive','unit-cost-efficiency','connect-the-luxury-2','district-buildings-first','science-leader-is-the-target'))
 if name.startswith('swap_'):
  add=name[5:].split('+')
  sibs={r for r in base if any(lf.family(r)==lf.family(q)for q in add)}
  return Arm(lane,name,add=add,remove=tuple(sibs))
 if name=='switch':return Arm(lane,name,add=('boosted-bargain-first-2','industry-before-the-army-2','settler-brake-counts-the-wanderer','science-victory-drive'),remove=('settler-brake-counts-the-wanderer-2',))
 if name=='clock':return Arm(lane,name,add=('boost-unlock-research','one-capped-city-calls-engineering','first-launch-keeps-research','spaceport-surplus-veto'))
 if name=='artstart':return Arm(lane,name,add=('culture-seat-fills-its-district-slots','culture-denial-heist','culture-seat-monuments-2','band-plays-the-stage-at-hand','culture-faith-site-per-theater-2'),remove=('culture-seat-monuments','culture-faith-site-per-theater-3'))

 if name=='withdraw':return Arm(lane,name,remove=diff)
 if name=='full':return Arm(lane,name,add=missing,remove=('city-campaign-3',))
 if name=='host':return Arm(lane,name,add=(forced(p)-forced(q))-base,remove=('city-campaign-3',))
 if name=='versions':
  siblings={q for t in missing for q in base if lf.family(t)==lf.family(q)}
  return Arm(lane,name,add=missing,remove=tuple(siblings))
 if name=='fromPost':
  return historical(lane,name,dict(genome_treatments=dict(treatments=sorted((eff(p)|eff(q))-{'city-campaign','siege-is-progress-2'}),forced=list(dict.fromkeys(q['genome_treatments']['forced']+p['genome_treatments']['forced'])))))
 if name=='restore':return Arm(lane,name,add=missing)
 if name=='forced':return Arm(lane,name,add=(forced(p)-forced(q))-base)
 if name=='defaults':return Arm(lane,name,add=held-base)
 if name=='dropDefaults':return Arm(lane,name,remove=held&base)
 if name=='noForce':return Arm(lane,name,override=[])
 if name=='dropCore':return Arm(lane,name,remove=eff(p)&(eff(p)-eff(q))&set(lf.read('science')))
 if name=='preAdds':return Arm(lane,name,add=eff(p)-base)
 if name=='cutCore':return Arm(lane,name,add=tuple(t for t in missing if t.startswith('culture-')))
 if name=='legal':return Arm(lane,name,add=tuple(lf.additions(sorted(missing),now(lane))[0]))
 if name=='arts':return Arm(lane,name,add=('culture-deck-seats-the-great-person-cards','culture-denial-heist','culture-seat-fills-its-district-slots','culture-seat-monuments-2','band-plays-the-stage-at-hand'))
 if name=='lost':return Arm(lane,name,add=tuple(t for t in sorted(eff(p)-base) if t.startswith(('culture-','band-'))))
 if name=='special':return Arm(lane,name,add=tuple(t for t in sorted(eff(p)-base) if t.startswith(('science-','research-','industry-','boosted-','district-'))))
 if name=='fleetB':return Arm(lane,name,add=eff(read('civvis-t11-20261211T062319Z'))-base)
 if name=='econ':return Arm(lane,name,add=('boosted-bargain-first-2','early-cities-keep-their-distance','industry-before-the-army-2'))
 if name=='safe':return Arm(lane,name,add=('walls-release-the-one-blow','doomed-blow-veto','military-alliance-shield-2'))
 if name=='other':return Arm(lane,name,add=('luxury-asks-pay-in-strategics-2','diplomatic-lane-forecast','tribute-and-friendship-land'))
 if name=='space':return Arm(lane,name,add=('campus-unlock-before-the-luxury','first-research-building-reserve','free-slot-campus-clock','parallel-library-backlog','spaceport-above-the-sea'))
 if name=='choices':return Arm(lane,name,add=('government-capacity-fallback','government-ladder-3','district-coverage-2','early-archers','unit-cost-efficiency'))
 if name.startswith('no_'):return Arm(lane,name,remove=name[3:].split('+'))
 if name.startswith('plus_'):return Arm(lane,name,add=name[5:].split('+'))
 if name in reg:return Arm(lane,name,add=(name,))
 raise ValueError(name)
def make_all(lanes,arms):
 for lane in lanes:
  base=make(lane,'base').active
  for name in arms:
   arm=make(lane,name)
   print(lane,name,arm.hash,len(arm.active),'+',len(arm.active-base),'-',len(base-arm.active),sorted(arm.active-base) if 0<len(arm.active-base)<20 else '', sorted(base-arm.active) if 0<len(base-arm.active)<20 else '',flush=True)
if __name__=="__main__":make_all(sys.argv[1].split(','),sys.argv[2:])
