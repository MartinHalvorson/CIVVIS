"""Export seats, not a second copy of the host archives. Validate the portable pairs against all published statistics."""
import csv,math,statistics,json,collections as C,sys,os,hashlib,gzip
from pathlib import Path
from pairs import LAB,digest,load_rows
def read(p):return json.loads(Path(p).read_text())
def portable(x):
 out={k:x.get(k)for k in ['win','victory','winner','turn','alive','cities_lost','cities_lost_100','cities','techs','units_lost','units_killed','capital_held','cpu_secs','secs']}
 for t in [40,60,100,150]:
  u=x['trace'].get(t,{})
  for k in ['cities','population','military','production','science','culture','techs','civics','trade_capacity','trade_routes','districts','fighters']:
   out[f'{k}_{t}']=u.get(k)
 for k in ['launch_earth_satellite','launch_moon_landing','launch_mars_colony','exoplanet_expedition']:out[k]=x.get('project_turns',{}).get(k)
 return {k:int(x) if type(x)==bool else x for k,x in out.items()}
def checkheader(h,meta):
 for k,val in dict(players=6,width=74,height=46,turns=250,city_states=9,speed='online',map='continents',difficulty='deity',rivals='firaxis-faithful',rival_chairs=5,rival_mod='rhai-5-live').items():
  assert h[k]==val,(meta['name'],k,h[k])
 science='science'in meta['profile']
 assert ('diplomatic'in h['victories'])!=science and 'religious'in h['victories']
 assert (h['target_mix']=='science')==science
 assert (h.get('seat_cheat_level')or 0)==(2 if meta['profile']=='rhai-5-live-science' else 0)
def maps(meta):
 root=LAB/meta['name'];m=read(root/'manifest.json')
 if meta['comparisons']=='source':
  g=set((root/'genome.txt').read_text().split())
  for i in range(m['n']//16):
   s=range(m['start']+i,m['start']+m['n'],m['n']//16)
   def run(w):
    p=root/f'{w}-{16*i:03}.jsonl'
    assert p.with_suffix('.sha256').read_text().strip()==digest(p)
    h,z=load_rows(p,g,s);checkheader(h,meta);return z
   yield '',i,run('base'),run('test')
 else:
  doc=read(LAB/(meta['name']+'.paired.json'))
  for i,b in enumerate(m.get('confirm_runs',[m])):
   s=range(b['start_seed'],b['start_seed']+b['games'])
   def run(w,d):
    tags=set((root/f'genome_{w}.txt').read_text().split())
    p=Path(d);assert doc['hashes'][p.name]==digest(p)
    h,z=load_rows(p,tags,s);checkheader(h,meta)
    return z
   base=run('baseline',b['baseline_jsonl'])
   for trial in b['arms']:yield trial['tag'],i,base,run(trial['tag'],trial['jsonl'])
def compact(q):return {k:v for k,v in q.items() if k not in ('cpu_secs','secs','game','genome')}
def emit(meta,rule,i,x,y):
 for k in ['seed','seat','game','civ','player_target','starting_land','difficulty']:assert x[k]==y[k]
 out=dict(run=meta['name'],rule=rule,block=i,seed=x['seed'],game=x['game'],seat=x['seat'],civ=x['civ'],target=x['player_target'],changed=int(compact(x)!=compact(y)))
 for k,v in [('base',x),('test',y)]:out.update({k+'_'+name:u for name,u in portable(v).items()})
 return out
def verify_numbers(name,items,summary):
 def chk(k,v):
  assert abs(float(summary[k])-v)<1e-6,(name,k,summary[k],v)
 def values(k):
  return [(float(v['base_'+k]),float(v['test_'+k]))for v in items if v['base_'+k]and v['test_'+k]]
 chk('pairs',len(items))
 assert len({r['seed']for r in items})==len(items)
 chk('changed_rows',sum(int(r['changed'])for r in items))
 xy=values('win');chk('base_wins',sum(a for a,b in xy));chk('test_wins',sum(b for a,b in xy))
 chk('gained',sum(a<b for a,b in xy));chk('lost',sum(a>b for a,b in xy))
 def effect(items,key):
  if key=='win':
   chk('delta_pp',100*statistics.mean(items));chk('se_pp',100*statistics.stdev(items)/math.sqrt(len(items)))
  else:
   chk(key+'_n',len(items));chk(key+'_mean',statistics.fmean(items));chk(key+'_se',statistics.stdev(items)/math.sqrt(len(items)))
 for key in ['win','turn','production_100','science_100','cities_lost_100','cities_lost']:effect([b-a for a,b in values(key)],key)
 for key in ['cpu_secs','secs']:effect([100*math.log(b*u/(a*v))for (a,b),(u,v)in zip(values(key),values('turn'),strict=True)],'log_'+key+'_per_turn_pct')
def export():
 table=read(LAB/'verified-primary.json')
 with gzip.open(LAB/'paired-games.csv.gz','wt',newline='',compresslevel=5)as fh:
  writer=None;n=0
  for meta in table['results']:
   for rule,i,l,r in maps(meta):
    for key in l:
     row=emit(meta,rule,i,l[key],r[key])
     if not writer:
      writer=csv.DictWriter(fh,fieldnames=list(row));writer.writeheader()
     writer.writerow(row);n+=1
   print(n,meta['name'],flush=True)
 assert n==table['totals']['paired_comparisons']
def verify():
 summary={(q['run'],q['rule']):q for q in csv.DictReader((LAB/'comparisons.csv').open())}
 # Avoid retaining all the uncompressed traces.
 by_key=C.defaultdict(list)
 keep=('win','production_100','science_100','cities_lost','cities_lost_100','cpu_secs','secs','turn')
 fields=['seed','changed']+[arm+'_'+k for arm in ('base','test')for k in keep]
 with gzip.open(LAB/'paired-games.csv.gz','rt',newline='')as fp:
  for row in csv.DictReader(fp):by_key[row['run'],row['rule']].append({k:row[k]for k in fields})
 assert set(by_key)==set(summary)
 for k,items in by_key.items():verify_numbers(k,items,summary[k])
 print('Verified',len(by_key),'contrasts and',sum(map(len,by_key.values())),'pairs')
if __name__=='__main__':
 if '--read'in sys.argv:verify()
 else:export();verify()
