from readlive import *
from package_study import dump_csv,out
from datetime import date,timedelta
info=[]
for g in json.loads((d/'rows.json').read_bytes()):
 r=g['row']
 if ls.level(r['difficulty'])!=8:continue
 f=d/'live'/ls.last_segment(g)['tag']
 s=json.loads(f.read_bytes())if f.exists() else {}
 l=ls.lane_name(r)
 setting=s.get('seat')or{}
 mask=setting.get('victories')or{}
 mods=setting.get('rival_mods')
 t=s.get('max_turns') or setting.get('max_turns')or setting.get('turn_limit')
 role=mask.get('culture' if l=='culture' else 'technology')
 won=int(r['outcome']=='win')
 path=ls.victory_name(r).lower()
 day=g['launched']
 info.append(dict(tag=g['key'],launched=day,lane=l,outcome=r['outcome'],own=int(won and path==l),won=won,victory=path,turns=r['turns'],role_enabled=None if role is None else int(role),mods=None if not s else int(bool(mods)),mask=(('D'if mask.get('diplomatic')else '-')+('R'if mask.get('religious')else '-')) if mask else '?',clock=t,summary=int(bool(s)),map_size=s.get('map_size'),city_states=setting.get('city_states'),speed=s.get('speed'),map_seed=setting.get('map_seed'),game_seed=setting.get('game_seed')))
for key,fn in [('all',lambda r:1),('no mod and enabled',lambda r:r['role_enabled'] and r['mods']==0),('also250dipoff',lambda r:r['role_enabled'] and r['mods']==0 and str(r['clock'])=='250' and r['mask'].startswith('-'))]:
 print(key)
 for day in ['2026-11','2026-12']:
  for l in ['science','culture']:
   rows=[r for r in info if r['launched'].startswith(day)and r['lane']==l and fn(r)]
   print(l,day,len(rows),sum(q['own']for q in rows),sum(q['won']for q in rows),sum(q['outcome']=='abandoned'for q in rows),Counter(r['clock']for r in rows).most_common(3))
print(min(r['launched']for r in info),max(r['launched']for r in info),Counter(r['outcome']for r in info),Counter(r['summary']for r in info))
dump_csv(out/'wide.csv',sorted(info,key=lambda r:r['tag']))

pick=[q for q in info if q['role_enabled']and q['mods']==0 and q['mask'].startswith('-')and q['clock']==250]
print('maps',len(pick),len(set(x['map_seed']for x in pick)),len(set(x['game_seed']for x in pick)))
print('settings',Counter((q['map_size'],q['city_states'],q['speed'])for q in pick))
print('repeats',Counter(q['map_seed']for q in pick).most_common(3))
