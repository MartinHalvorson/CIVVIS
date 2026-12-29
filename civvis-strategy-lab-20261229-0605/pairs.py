"""Validate and summarize paired game runs, using differences at fixed seed and player."""
import collections as C,json,statistics as s,sys,math,os,hashlib,re,pathlib as P
LAB=P.Path(os.environ['LAB'])
def digest(path):
 with open(path,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def load_rows(path,expected,seeds):
 h=None; r={};tags=None;rival_n=C.Counter();rivals={}
 with open(path) as fp:
  for line in fp:
   row=json.loads(line);kind=row['kind']
   if kind=='header':
    if h: assert h['genes']==row['genes'] and h['build']['commit']==row['build']['commit']
    h=row
   if kind=='rival':
    rival_n[row['seed']]+=1
    for snap in row.get('trace',[]):
     if snap['turn']==100:rivals.setdefault(row['seed'],[]).append(snap['science'])
   if kind!='game':continue
   seed=row['seed'];assert seed not in r and len(row['genome'])==len(h['genes'])
   if tags is None:
    tags={k for k,v in zip(h['genes'],row['genome']) if v=='1'}
    assert tags==expected,(path,len(tags),len(expected),tags^expected)
    genome=row['genome']
    if h.get('prior'):assert [int(x) for x in genome]==h['prior']
   else:assert row['genome']==genome
   if h['target_mix']=='science':assert row['player_target']=='science'
   row['trace']={t['turn']:t for t in row.get('trace',[])}
   r[seed]=row
 assert set(r)==set(seeds),(path,len(r),len(seeds))
 if rival_n:assert all(rival_n[x]==h['rival_chairs'] for x in seeds),rival_n
 for k,v in r.items():
  if k in rivals:v['rival100']=max(rivals[k])
 return h,r
def summary(d):
 n=len(d)
 return dict(n=n,mean=s.fmean(d) if n else None,se=s.stdev(d)/math.sqrt(n) if n>1 else None,median=s.median(d) if n else None)
def compare(rows):
 base,arm=zip(*rows)
 def stat(func):
  xy=[(func(x),func(y)) for x,y in rows];xy=[(a,b) for a,b in xy if a!=None and b!=None]
  return dict(base=s.fmean(a for a,b in xy) if xy else None,arm=s.fmean(b for a,b in xy) if xy else None,**summary([b-a for a,b in xy]))
 w=stat(lambda x:100*int(x['win']))
 per_seed=lambda g:{k:v for k,v in g.items() if k not in ('cpu_secs','secs','game','genome')}
 r=dict(n=len(rows),base_wins=sum(g['win'] for g in base),arm_wins=sum(g['win'] for g in arm),win_pp=w,
    flips=dict(gains=sum(y['win'] and not x['win'] for x,y in rows),losses=sum(x['win'] and not y['win'] for x,y in rows)),
    changed=sum(per_seed(x)!=per_seed(y) for x,y in rows),
    base_victories=dict(C.Counter(('win-' if g['win'] else 'loss-')+str(g['victory']) for g in base)),
    arm_victories=dict(C.Counter(('win-' if g['win'] else 'loss-')+str(g['victory']) for g in arm)),
    base_targets=dict(C.Counter(g['player_target'] for g in base)),arm_targets=dict(C.Counter(g['player_target'] for g in arm)))
 for k in ('turn','alive','cities_lost_100','cities_taken_100','rival_war_turns','cities_lost','units_lost','units_killed','score_share','rank','techs','techs_boosted','cities','secs','cpu_secs','rival100'):
  if any(isinstance(g.get(k),(float,int)) for g in base+arm):
   vals=stat(lambda g:g.get(k) if isinstance(g.get(k),(float,int)) else None)
   if vals['n']:r[k]=vals
 for k in ('secs','cpu_secs'):
  if all(g.get(k,0)>0 for g in base+arm):
   r[k+'_per_turn']=stat(lambda x:x[k]/x['turn'])
   r['log_'+k+'_per_turn_pct']=summary([100*math.log(y[k]*x['turn']/(x[k]*y['turn'])) for x,y in rows])
   r['log_'+k+'_pct']=summary([100*math.log(y[k]/x[k]) for x,y in rows])
 for t in (40,50,60,80,100,125,150):
  for k in ('cities','population','production','science','culture','techs','civics','trade_routes','trade_capacity','districts','amenity_balance','military','food','treasury','net_gold','alive','near_housing','luxuries','fighters'):
   z=stat(lambda x:x['trace'].get(t,{}).get(k))
   if z['n']:r[f'{k}_{t}']=z
 return r
def process(label):
 root=LAB/label; m=json.loads((root/'manifest.json').read_text())
 runs=m.get('confirm_runs',[m]);pairs=C.defaultdict(list);block_results=C.defaultdict(list);all_seeds=set();policies={};records={};sha=None
 for block in runs:
  seeds=list(range(block['start_seed'],block['start_seed']+block['games']));assert not set(seeds)&all_seeds;all_seeds.update(seeds)
  base=set((root/'genome_baseline.txt').read_text().split())
  h,b=load_rows(block['baseline_jsonl'],base,seeds)
  if sha:assert sha==h['build']['commit']
  sha=h['build']['commit']
  records[P.Path(block['baseline_jsonl']).name]=digest(block['baseline_jsonl'])
  if m['profile']=='rhai-5-science-unassisted':assert h.get('seat_cheat_level',0)==0
  if m['profile']=='rhai-5-live-science':assert h.get('seat_cheat_level')==2
  for a in block['arms']:
   tag=a['tag']
   assert a['baseline_was_on']==(tag in base)
   expected=(base^{tag})-set(a['replaced_siblings'])
   gfile=root/('genome_'+tag+'.txt')
   assert expected==set(gfile.read_text().split())
   hh,aa=load_rows(a['jsonl'],expected,seeds)
   records[P.Path(a['jsonl']).name]=digest(a['jsonl'])
   assert all(h.get(k)==hh.get(k) for k in h if k not in ('batch','build','prior')) and h['build']['commit']==hh['build']['commit']
   rows=[(b[k],aa[k]) for k in seeds]
   for offset,(x,y) in enumerate(rows):
    assert x['game']==y['game']==offset,(label,block.get('block'),offset,x['game'],y['game'])
    for k in ['seed','seat','difficulty','player_target','civ','starting_land']:
     assert x[k]==y[k],(label,offset,k,x[k],y[k])
   pairs[tag].extend(rows);br=compare(rows)
   block_results[tag].append({k:br[k] for k in ('n','base_wins','arm_wins','win_pp','flips','changed')})
   policies[tag]=dict(added=sorted(expected-base),removed=sorted(base-expected))
 result=dict(label=label,profile=m['profile'],args=m['profile_args'],build=sha,seat_bonus=h.get('seat_cheat_level'),hashes=records,blocks=dict(block_results),by_tag={})
 for tag,rows in pairs.items():
  r=compare(rows);r.update(policies[tag]);result['by_tag'][tag]=r
  print('+' if r['added'] else '-',tag,f"{r['base_wins']}->{r['arm_wins']}/{r['n']} {r['win_pp']['mean']:+.1f} ±{r['win_pp']['se']:.1f} pp; changed {r['changed']};",*(f"{k} {r[k]['mean']:+.2f}" for k in ('production_100','science_100','cities_lost_100','log_cpu_secs_per_turn_pct') if k in r))
 (LAB/(label+'.paired.json')).write_text(json.dumps(result,indent=2)+'\n')
 return result
if __name__=='__main__':
 for label in sys.argv[1:]:process(label)
