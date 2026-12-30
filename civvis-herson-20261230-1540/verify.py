from pathlib import Path
import json,csv,math,statistics as st,sys
p=Path.cwd()
seeds=set();pairs=[];n=0
for label in sys.argv[1:]:
 folder=p/label
 manifest=json.load(open(folder/'manifest.json'))
 report=json.load(open(label+'.json'));studies=json.load(open(folder/'study.json'))
 assigned='--assigned-lanes-stay'in manifest['profile_args']
 assert assigned==(label in ('mixed','unassisted'))
 rows=list(csv.DictReader(open(folder/'pairs.csv')))
 keys={int(x['seed'])for x in rows}
 assert len(rows)==600 and len(keys)==300 and not seeds&keys
 seeds|=keys;pairs+=rows
 for result in report['results']:
  tag=result['tag']
  gw=result['metrics']['win_pp'];assert gw['paired'] and gw['n_on']==gw['n_off']==300
  a=studies[tag];matched=[x for x in rows if x['tag']==tag]
  assert len(matched)==300 and len({x['seed']for x in matched})==300
  for sign in ['off','on']:
   wins=sum(int(y['win_'+sign])for y in matched); assert math.isclose(wins/3,gw['mean_'+sign])
   assert sum(int(y['win_'+sign])for y in matched if y['ending_'+sign]=='science')==sum(int(y['science_win_'+sign]) for y in matched)
  assert math.isclose(100*a['win']['change'][0],gw['delta'],abs_tol=1e-8)
  assert math.isclose(100*a['win']['change'][1],gw['se'],abs_tol=1e-8)
  assert abs(a['up']-a['down']-gw['delta']*3)<1e-7
  print(label,tag,round(gw['delta'],3),round(gw['se'],3),result['block_confirmation']['status'])
 for f in folder.glob('block_*.jsonl'):
  expected=set((folder/('genome_'+f.stem.split('_',2)[2].removeprefix('arm_')+'.txt')).read_text().split())
  seen=set()
  for line in f.open():
   x=json.loads(line)
   if x['kind']=='header':
    flags=x['genes'];assert x['build']['commit']==(p/(label+'.rev')).read_text().strip()
   if x['kind']!='game':continue
   assert expected=={g for g,active in zip(flags,x['genome'],strict=True) if active=='1'}
   assert x['seed'] not in seen and x['seed'] in keys;seen.add(x['seed']);n+=1
  assert len(seen)==150
print(n,'games',len(seeds),'map seeds',len(pairs),'comparisons')
assert n==3*len(seeds) and 2*len(seeds)==len(pairs)
if n==3600:
 with open('paired-results.csv','w')as f:
  o=csv.DictWriter(f,fieldnames=pairs[0]);o.writeheader();o.writerows(pairs)
