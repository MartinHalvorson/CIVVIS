import json,os,sys,pathlib,collections as C,statistics as st
from pairs import LAB,summary
def rows(f):return {g['seed']:g for g in map(json.loads,open(f)) if g['kind']=='game'}
def main(n):
 m=json.loads((LAB/n/'manifest.json').read_text());z={}
 for block in m.get('confirm_runs',[m]):
  base=rows(block['baseline_jsonl'])
  for a in block['arms']:
   r=rows(a['jsonl']);groups=z.setdefault(a['tag'],{})
   for s,g in base.items():
    h=r[s]; assert h['player_target']==g['player_target'] and g['seat']==h['seat']
    lane=g['player_target'];groups.setdefault(lane,[]).append((g,h))
 results=C.defaultdict(dict)
 for tag,groups in z.items():
  for l,items in sorted(groups.items()):
   stats=dict(base=sum(x['win'] for x,y in items),test=sum(y['win'] for x,y in items),**summary([100*(int(y['win'])-int(x['win'])) for x,y in items]))
   stats['new']=sum(not x['win'] and y['win'] for x,y in items)
   stats['lost']=sum(x['win'] and not y['win'] for x,y in items)
   stats['outcomes']=dict(C.Counter(f"{'won' if y['win'] else 'lost'} {y['victory']}" for x,y in items))
   print(l,stats['n'],f"{stats['base']}->{stats['test']}",f"{stats['mean']:+.1f} ±{stats['se']:.1f}",stats['new'],stats['lost'])
   results[tag][l]=stats
 (LAB/(n+'.lanes.json')).write_text(json.dumps(results,indent=1)+'\n')
if __name__=='__main__':main(sys.argv[1])
