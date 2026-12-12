from ledger_study import *
orig=read_sample()
for l in refs:
 x=live(l,orig)
 for c in dict.fromkeys(r['cohort']for r in x):
  a=[r for r in x if r['cohort']==c]
  ss=[read(r['seg'][-1])['seat']for r in a]
  print(l,c,len(a),len({(s.get('map_seed'),s.get('game_seed'))for s in ss}),Counter(str(s.get('modes'))for s in ss),len({r['leader']for r in a}),Counter(s.get('city_states')for s in ss))
  if any(s['players']!=6 or s['map']!='Continents.lua' or s.get('size')!='MAPSIZE_SMALL'or s['max_turns']!=250 for s in ss):print("check setup")
