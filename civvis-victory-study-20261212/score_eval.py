from score_read import *
import datetime,csv,time
def decode():
 r.SUMMARY_REF=ref+':runs/{tag}/summary.json'
 known=r.tables_of(repo,tags)
 rated=r.tournament_games(rows,specs,lambda t:known)
 results=r.win_rates(rated)
 print('official',len(rated),results['to'],flush=True)
 bykey={}
 modded={rank.game_key(x)for x in rows if x.get('rival_mods')}
 for series in rank.tournament_series(rows,specs,detail=True,enforce_victories=False):
  for key,ending in series['played']:
   at=r.started(key,ending); level=rank.level(ending.get('difficulty'))
   if level not in r.RATE_LEVELS or not at or key in modded:continue
   sub=known.get(ending.get('tag') or key)
   if r.MODDED in (sub,known.get(key)):continue
   group=sub or known.get(key)
   if group is None: continue
   won=ending['outcome']=='win'
   route=ls.victory_name(ending).lower()
   if won and route not in ('science','culture','diplomatic','domination','religious','score'):print(route,ending['victory'])
   bykey[key]=dict(start=at.isoformat(),tag=key,level=level,group=group,lane=ls.lane_name(ending),won=int(won),victory=route)
 assert Counter((datetime.datetime.fromisoformat(q['start']),q['level'],bool(q['won']),q['group'])for q in bykey.values())==Counter(rated)
 data=sorted([q for q in bykey.values() if q['level'] in dict(r.RATE_TABLES).get(q['group'],[])],key=lambda q:q['start'])
 return data
def stats(data):
 end=datetime.datetime.fromisoformat(data[-1]['start'])
 print('through',end, len(data))
 for days in (2,7,30,'all'):
  sel=[q for q in data if q['level']==8 and q['group']!='duel' and (days=='all' or datetime.datetime.fromisoformat(q['start'])>end-datetime.timedelta(days=days))]
  for group in ('on','off','religion_off','all'):
   s=[q for q in sel if group=='all' or q['group']==group]
   def row(s):
    won=[q for q in s if q['won']]
    return (len(s),len(won),sum(q['victory']=='science'for q in won),sum(q['victory']=='culture'for q in won),sum(q['victory']=='diplomatic'for q in won))
   print(days,group,row(s),*[row([q for q in s if q['lane']==lane])for lane in ('science','culture')])
if __name__=='__main__':
 data=decode()
 stats(data)
 with (d/'scoreboard.csv').open('w')as f:
  w=csv.DictWriter(f,list(data[0]),lineterminator='\n');w.writeheader();w.writerows(data)
