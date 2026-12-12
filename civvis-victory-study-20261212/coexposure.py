from package_study import *
from live_analysis import data,test
import statistics
from collections import defaultdict
sets=read(d/'flag-audit.json')
tracking='chase-every-boost city-target-meets-the-map spaceport-surplus-veto culture-cold-war-window lane-culture-spending never-an-empty-queue-2 never-an-empty-queue-3 naval-recon naval-recon-2 science-multiplier-payoff science-victory-drive science-victory-drive-2 culture-seat-monuments culture-seat-monuments-2 culture-seat-fills-its-district-slots culture-denial-heist culture-deck-seats-the-great-person-cards culture-keeps-every-border-open culture-keeps-every-border-open-2 band-plays-the-stage-at-hand'.split()
records=[]
for lane in ('science','culture'):
 rows=data(lane)
 t11=[r for r in rows if r['cohort']=='T11 restored' and r['mask'] in (('--','-R')if lane=='science'else ('--',))]
 tag='city-target-meets-the-map'if lane=='science'else 'lane-culture-spending'
 wanted=[tag]+tracking
 win=[r for r in rows if r['own'] and r['cohort']in ('Nov16-21','T7 pre')]
 print(lane,'winners',len(win),'missing',[(t,sum(t in r['genome']for r in win))for t in tracking if not all(t in r['genome'] for r in win)])
 for r in rows:
  records.append(dict(tag=r['tag'],**{t:int(t in r['genome'])for t in tracking}))
 t=set().union(*(set(r['genome'])for r in t11))
 exact=[g for g in t if all((g in r['genome'])==(tag in r['genome'])for r in t11)]
 neg=[g for g in t if all((g in r['genome'])!=(tag in r['genome'])for r in t11)]
 print(lane,'exact',len(exact),sorted(exact)[:10],'neg',len(neg),sorted(neg)[:6])
 arms=[[r for r in t11 if (tag in r['genome'])==active]for active in [False,True]]
 for z in arms:print('force median',statistics.median(r['force']for r in z),'masks',Counter(r['mask'] for r in z),'210+',sum(r['n']>210 for r in z),'lost',sum(r['dead']for r in z))
 keys=['science100','techs150','cities100','population100','own']if lane=='science'else ['culture_100','faith_per_turn_150','concerts','humanism','cold_war145','concert155']
 for k in keys:print(k,test(*arms,k))
 print('same dates',len(set(r['day']for r in arms[0])&set(r['day']for r in arms[1])))
dump_csv(out/'exposures.csv',records)
