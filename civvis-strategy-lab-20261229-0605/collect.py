import live_loss_audit as audit, json, os,pathlib,sys,statistics
from collections import Counter
base=pathlib.Path(os.environ['LAB'])
runs=pathlib.Path.home()/"civvis-civ6-runs/control"
rows=[json.loads(l) for l in open(base/'ledger-start.jsonl')]
ledger=(base/'start-revisions.txt').read_text().splitlines()[1]
games=audit.select(rows,'continents',audit.live.level("DIFFICULTY_DEITY"),'2026-12-23',[])
summaries={t:audit.read_summary(b.read_bytes() if isinstance(b,pathlib.Path) else b) for t,k,b in audit.read_artifacts(pathlib.Path.cwd(),ledger,runs,[g['row']['tag'] for g in games],['summary.json'])}
print(len(games),len(summaries),Counter((g['row']['target'],g['row']['outcome']) for g in games))
data=[]
for g in games:
 r=g['row'];t=r['tag']; s=summaries.get(t) or {}
 if not s: continue
 lane=r['target']; victory=s.get('seat',{}).get('victories',{})
 em=(s.get('economy_marks') or {}) if not audit.live.segment(t) else {}; e=em.get('100',{})
 pm=s.get('policy_tech_marks') or {};offers=pm.get('offers') or {};pol=pm.get('policies') or {}; tech=pm.get('techs') or {}
 data.append(dict(game=g,summary=s))
 if lane=='science':
  print(t,r['civ'][13:],r['outcome'], s.get('rival_mods_active'),[k for k,v in victory.items() if not v],str(s.get('decider_revisions'))[:10])
  print(' t100',*[str(k)+'='+str(e.get(k)) for k in ['cities','population','housing_capped','amenity_short','campuses','districts','production','science','rival_science','trade_routes','trade_capacity']])
  print(' first tech',*[str(k)+'='+str(tech.get('TECH_'+k)) for k in ['CURRENCY','APPRENTICESHIP','EDUCATION','INDUSTRIALIZATION','ROCKETRY']])
  print(' first/active',*[(k,offers.get('POLICY_'+k),pol.get('POLICY_'+k)) for k in ['GOD_KING','SERFDOM','LIBERALISM','RATIONALISM']])
print('summaries without segment',sum(1 for g in games if not audit.live.segment(g['row']['tag'])))
(base/'cohort.json').write_text(json.dumps(data))
