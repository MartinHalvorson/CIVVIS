import json,os,pathlib,sys
from observe import game_rows
from pairs import LAB,summary,compare
from boardstats import measure,marks,diffs
TAG='science-feudalism-for-builders'
def compare_variants(n,lab):
 r=LAB/'research'/n/lab
 earlier=game_rows(LAB/n/('arm_'+TAG+'.jsonl'))
 tested=game_rows(r/'games.jsonl')
 assert set(earlier)==set(tested) and len(earlier)==32
 assert all(earlier[v]['genome']==tested[v]['genome'] and earlier[v]['seat']==tested[v]['seat'] for v in earlier)
 for arm in [earlier,tested]:
  for u in arm.values():u["trace"]={t["turn"]:t for t in u["trace"]}

 x=compare([(earlier[v],tested[v]) for v in earlier])
 a=LAB/'observe'/n/'test';b=r/'boards';xy=[(marks(f),marks(b/f.name)) for f in a.glob('*.jsonl')]
 x['times']=diffs([(o[0],p[0]) for o,p in xy]);x['point100']=diffs([(measure(o,100),measure(p,100)) for o,p in xy if 100 in o[2] and 100 in p[2]])
 (r/'over-earliest.json').write_text(json.dumps(x,indent=1)+'\n')
 print(n,'earliest vs '+lab,x['base_wins'],x['arm_wins'],*(f"{k} {x[k]['mean']:+.2f}±{x[k]['se']:.2f}" for k in ('production_100','science_100','cities_lost_100')))
 if not (r/'economy.json').exists():
  import vstats
  vstats.process(n,lab)
 for path in [LAB/(n+'.economy.json'),r/'economy.json']:
  y=json.load(path.open())
  print(' ' if path.parent==LAB else ' *',[(k,v['n'],v['median']) for k in ('feudalism','recorded_history','second','natural_philosophy') if (v:=y['milestones'].get(k))],[(k,d['sum_base'],d['sum_test']) for k in ('charges','natural_philosophy_turns','standing') if (d:=y['100_all'].get(k))])
if __name__=='__main__':
 for n in sys.argv[2:]:compare_variants(n,sys.argv[1])
