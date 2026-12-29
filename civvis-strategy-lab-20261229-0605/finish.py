"""What actually completed in the recorded Science games, or remained unseen."""
import json,os,pathlib,collections as C,statistics as st
l=pathlib.Path(os.environ['LAB']);games=json.load(open(l/'cohort.json'))
rows=[]
for x in games:
 r=x['game']['row'];s=x['summary']
 if r['target']!='science':continue
 data=json.load((l/'turns'/(r['tag']+'.json')).open());a=[v[0] for v in data.values()]
 def first(f):return next((d['turn'] for d in a if f(d)),None)
 def kt(tag):return first(lambda d:tag in d['techs'])
 def ctag(tag):return first(lambda d:tag in d['civics'])
 def build(tag):return first(lambda d:any(tag in c['buildings'] for c in d['cities']))
 def dis(tag):return first(lambda d:any(tag in c['districts'] for c in d['cities']))
 def begin(tag):return first(lambda d:any(tag in str(c['producing']) for c in d['cities']))
 q={k:kt(k) for k in ['education','apprenticeship','industrialization','chemistry','radio','rocketry','satellites','nanotechnology','smart_materials','offworld_mission']}
 q.update({k:build(k) for k in ['university','research_lab','library','factory','coal_power_plant','gov_science']})
 q.update({k:dis(k) for k in ['spaceport','industrial_zone','government']});q.update({k:ctag(k) for k in ['the_enlightenment','exploration','civil_engineering','class_struggle']})
 q['royal_society']=q.pop('gov_science');q['tag']=r['tag'];q['end']=r['turns'];q['reason']=s.get('victory_target');q['outcome']=r['victory'];q['start_pad']=begin('DISTRICT_SPACEPORT')
 for k in ['LAUNCH_EARTH_SATELLITE','LAUNCH_MOON_LANDING','LAUNCH_MARS','LAUNCH_EXOPLANET','LASER_STATION']:
  q[k]=begin(k)
 q['maxlabs']=max(sum('research_lab' in c['buildings'] for c in b['cities']) for b in a)
 q['maxuniv']=max(sum('university' in c['buildings'] for c in b['cities']) for b in a);q['maxpads']=max(sum('spaceport' in c['districts'] for c in b['cities']) for b in a)
 q['arm']={k:k in s['genome_treatments']['treatments'] for k in ['science-victory-drive','chemistry-before-the-rocket','first-pad-calls-the-builders','science-denial-trains-spies','royal-society-feeds-the-launch']}
 rows.append(q)
print('first turn seen Education Univ Indust Chem Lab Radio Rocketry begin_pad completed MaxLab MaxUniv Royal launch moon turnEnd')
for q in rows:print(q['tag'][-10:],*[q[k] or '-' for k in ['education','university','industrialization','chemistry','research_lab','radio','rocketry','start_pad','spaceport','maxlabs','maxuniv','royal_society','LAUNCH_EARTH_SATELLITE','LAUNCH_MOON_LANDING','end']],q['outcome'])
print(C.Counter(tuple(r['arm'].values()) for r in rows))
(l/'science-finish.json').write_text(json.dumps(rows,indent=1)+'\n')
