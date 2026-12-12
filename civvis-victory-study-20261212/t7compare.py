from live_analysis import *
for l in ['science','culture']:
 a=[r for r in marked(l) if r['cohort'] in ('T7 pre','T7 cut','T11 restored') and r['mask']in (('--','-R')if l=='science'else('--',))]
 phases=group(a,['T7 pre','T7 cut','T11 restored'])
 q='t1campus t1library t1univ t1lab t3campus writing education chemistry cities_100 pop_100 campus_100 library_100 techs_100 science_100 techs_150 science_150 univ_150 lab_150 rocketry t1spaceport satellites nanotechnology smart_materials offworld_mission' if l=='science'else 't1monument t3monument t1theater t3theater t1amph t1museum monument_100 theater_100 holy_100 works_100 humanism conservation cold_war faith_per_turn_100 faith_150 tourism_per_turn_100 tourism_per_turn_150 percent150 concerts ctourism tourists target pct'
 print(l);describe(phases,q)
 for n,rows in phases:
  h=[('education',90),('chemistry',125),('rocketry',150),('t1spaceport',155),('satellites',160),('offworld_mission',185)] if l=='science'else[('t1monument',40),('t1theater',65),('t3theater',90),('humanism',100),('cold_war',145),('concert',155)]
  print(n,len(rows),*[f'{k}{v}={sum((r.get(k)or 999)<=v for r in rows)}'for k,v in h])
