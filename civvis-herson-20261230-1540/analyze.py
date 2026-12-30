import sys,json,csv,hashlib,random,math,statistics as st,collections
from pathlib import Path
def exact(up,down):
 n=up+down
 return min(1,2*sum(math.comb(n,k)for k in range(min(up,down)+1))/2**n)
def interval(ds):
 rng=random.Random(19601030);blocks=[ds[:150],ds[150:]]
 boot=sorted(sum(sum(rng.choices(b,k=len(b)))for b in blocks)*100/len(ds) for _ in range(20000))
 return boot[499],boot[19499]
def summarize(values):
 x=[t for t in values if t!=None];n=len(x)
 return [st.mean(x),st.stdev(x)/math.sqrt(n),n]if n>1 else [None,None,n]
def results(x):
 at={z['turn']:z for z in x['trace']};f=x.get('settler_fates',{});times=f.get('founded',[])
 return dict(win=int(x['win']),science_win=int(x['win']and x['victory']=='science'),city3=min(61,x.get('city_three_turn')or 61),got3=int((x.get('city_three_turn')or 61)<=60),cities60=at[60]['cities'],techs60=at[60]['techs'],sci60=at[60]['science'],pop60=at[60]['population'],prod100=at.get(100,{}).get('production'),cities100=at.get(100,{}).get('cities'),alive100=int(at[100]['alive'])if 100 in at else None,cityloss=x['cities_lost'],founded=len(times),founder_age=st.mean(times) if times else None,barbarian=len(f.get('taken_by_barbarians',[])),major_minor=len(f.get('taken_by_rivals',[])),unresolved=len(f.get('never_founded',[]))+len(f.get('lost',[])),log_cpu=100*math.log(x['cpu_secs']/x['turn']),log_elapsed=100*math.log(x['secs']/x['turn']))
def stats(rows):
 up=sum(r['win_on']>r['win_off']for r in rows);down=sum(r['win_on']<r['win_off']for r in rows)
 a=dict(n=len(rows),up=up,down=down,p=exact(up,down))
 for key in [t[:-3]for t in rows[0] if t.endswith('_on') and t!='ending_on']:
  x=[r[key+'_on']for r in rows];y=[r[key+'_off']for r in rows]
  x,y=map(list,zip(*[(i,j)for i,j in zip(x,y)if i!=None and j!=None]))
  ds=[i-j if i!=None and j!=None else None for i,j in zip(x,y)]
  a[key]=dict(on=summarize(x)[0],off=summarize(y)[0],change=summarize(ds))
  if key in ('win','science_win','got3'):a[key]['wins']=[sum(y),sum(x)]
  if key=='win' and len(rows)==300:a['ci']=interval(ds)
 return a
def analyze(label):
 p=Path(label);man=json.load(open(p/'manifest.json'));build=(Path(label+'.rev').read_text().strip());versions=set();heads=[];raw=0;allgames=[]
 def load(file):
  nonlocal raw
  data={};head=None
  for l in open(file):
   x=json.loads(l)
   if x['kind']=='header':
    head=x;i=x['genes'];assert len(set(i))==len(i)
    assert head['build']['commit']==build and not head['build']['dirty']
    versions.add(head['build']['binary_sha256']);heads.append({k:v for k,v in x.items()if k not in ['genes','families','prior','contested_field_genes','batch']})
    assert [x[k]for k in ['players','city_states','width','height','map','speed','difficulty','turns','rival_chairs']]==[6,9,74,46,'continents','online','deity',250,5]
    assert ('diplomatic'in x['victories'])==(label=='mixed')
    continue
   if x['kind']!='game':continue
   assert x['seed'] not in data
   if label!='mixed':assert x['player_target']=='science'
   data[x['seed']]=(x,{t for t,v in zip(i,x['genome'],strict=True) if v=='1'})
   raw+=1
  assert len(data)==150
  return data
 arms=collections.defaultdict(list);allseeds=set()
 for b in man['confirm_runs']:
  base=load(b['baseline_jsonl']);seeds=set(range(b['start_seed'],b['start_seed']+150))
  assert base.keys()==seeds and not seeds&allseeds
  allseeds|=seeds
  for a in b['arms']:
   tag=a['tag'];arm=load(a['jsonl']); assert arm.keys()==seeds and not a['replaced_siblings']
   for seed in sorted(seeds):
    (x,xg),(y,yg)=(arm[seed],base[seed])if a['baseline_was_on']else(base[seed],arm[seed])
    assert all(x[k]==y[k]for k in ['civ','seat','seed','player_target','starting_land','difficulty'])
    assert 'settler-turns-home-at-once'in yg and xg|{tag}==yg and tag not in xg
    o=dict(profile=label,tag=tag,block=b['block'],seed=seed,civ=x['civ'],seat=x['seat'],target=x['player_target'],ending_off=x.get("victory"),ending_on=y.get("victory"))
    for k,r in [('off',x),('on',y)]:
     for t,v in results(r).items():o[t+'_'+k]=v
    arms[tag].append(o);allgames.append(o)
 assert len(versions)==1 and raw==900 and len(allseeds)==300 and len(allgames)==600
 print(label,build,raw,len(allseeds))
 reports={}
 for tag,rows in arms.items():
  a=stats(rows);a['blocks']=[stats(rows[:150]),stats(rows[150:])]
  print(tag,a['win']['wins'],a['up'],a['down'],round(a['p'],5),a['ci'],[k['win']['wins']for k in a['blocks']])
  print([(key,round(a[key]['change'][0],3),round(a[key]['change'][1],3))for key in ['city3','cities60','techs60','sci60','prod100','barbarian','log_cpu']])
  reports[tag]=a
 (p/'study.json').write_text(json.dumps(reports,indent=1))
 (p/'readback.json').write_text(json.dumps(heads,indent=1))
 with open(p/'pairs.csv','w')as f:
  w=csv.DictWriter(f,fieldnames=allgames[0]);w.writeheader();w.writerows(allgames)
if __name__=='__main__':
 for l in sys.argv[1:]:analyze(l)
