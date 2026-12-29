"""One row per contrast in primary pairs. Reproduce uncertainty by counts alone. No pooling."""
from pairs import LAB,digest
import collections as C,math,os,json,csv,re
from scipy.special import betaincinv
from scipy.stats import binomtest
from pathlib import Path
def get(q):return json.loads(q.read_text())
def exact(k,n,alpha=.025):
 if n==0:return(0.,1.)
 assert 0<=k<=n
 return(0. if not k else float(betaincinv(k,n-k+1,alpha/2)),1. if k==n else float(betaincinv(k+1,n-k,1-alpha/2)))
def interval(g,l,n):
 # With win indicator changes in {-1,0,+1}, E(delta)=Pr(flip)*(2 Pr(gain|flip)-1).
 # Two 97.5% exact intervals, joint coverage at least 95% on iid maps. No asymptotic zero SE assertion.
 d=g+l;q=exact(d,n);p=exact(g,d)
 x=[100*v*(2*t-1) for t in p for v in q];lo=min(x);hi=max(x)
 assert lo<=100*(g-l)/n<=hi
 assert (lo>0)==(p[0]>.5 and q[0]>0) and (hi<0)==(p[1]<.5 and q[0]>0)
 return lo,hi
titles={'bundle':'Six integrated corrections','slot':'Count occupied district slots','mach':'Require the other Machinery prerequisite','guard':'Keep the garrison during pursuit','repair':'Keep a safe repair assignment','uu':'Train the unique Archer'}
prs={'bundle':'12323 12352 12365 12380 12470 12492','slot':12323,'mach':12352,'repair':12365,'guard':12380,'uu':12404}
out=[]
def emit(meta,title,tag,stats,role,starts,baseline,pr='',status='',options=()):
 n=stats['n'];g,l=[stats['flips'][k]for k in ['gains','losses']]
 assert n==meta['maps'] and stats['changed']>=g+l and stats['arm_wins']-stats['base_wins']==g-l
 lo,hi=interval(g,l,n);delta=100*(g-l)/n
 assert math.isclose(stats['win_pp']['mean'],delta,abs_tol=1e-8)
 assert math.isclose(stats['win_pp']['se'],100*math.sqrt((g+l-(g-l)**2/n)/(n*(n-1))),abs_tol=1e-8)
 profile=meta['profile'];bonus=2 if profile=='rhai-5-live-science' else 0
 assert (str(options[options.index('--seat-cheat-level')+1])if '--seat-cheat-level'in options else '0')==str(bonus)
 civ=options[options.index('--seat-civ')+1] if '--seat-civ' in options else ''
 assert n%len(starts)==0
 r=dict(run=meta['name'],experiment=title,category=role,baseline=baseline,profile=profile,seat_bonus=bonus,civilization=civ,
   pairs=n,base_wins=stats['base_wins'],test_wins=stats['arm_wins'],gained=g,lost=l,changed_rows=stats['changed'],delta_pp=delta,se_pp=stats['win_pp']['se'],lower95_pp=lo,upper95_pp=hi,
   exact_p=binomtest(g,g+l).pvalue if g+l else 1.,official_status_on_minus_off=status)
 for k in ['production_100','science_100','cities_lost_100','cities_lost','log_cpu_secs_per_turn_pct','log_secs_per_turn_pct','turn']:
  for f in ['n','mean','se']: r[k+'_'+f]=stats.get(k,{}).get(f)
 r.update(rule=tag,pr=pr,source=meta['source'],maps_per_block=n//len(starts),start_seeds=' '.join(str(q) for q in starts),baseline_genome_sha256=meta['baseline'],proof_sha256=meta['proof'])
 out.append(r)
index=get(LAB/'verified-primary.json')
for m in index['results']:
 k=m['name'];p=LAB/k;f=get(p/'manifest.json')
 if m['comparisons']=='rules':
  src=LAB/(k+'.paired.json')
  assert digest(src)==m['proof'] and digest(p/'genome_baseline.txt')==m['baseline']
  d=get(src);seeds=[b['start_seed']for b in f.get('confirm_runs',[f])]
  states={}
  if len(seeds)>1:
   states=dict(re.findall(r'^### `([^`]+)`[^\n]*\n+Per-block confirmation \(`([^`]+)`',(LAB/(k+'.md')).read_text(),re.M))
   assert set(d['by_tag'])==set(states),(k,states)
  for tag,s in d['by_tag'].items():
   status=states.get(tag,'')
   t=('Replace '+','.join(s['removed'])+' with '+','.join(s['added']))if s['added']and s['removed']else ('Add '+tag if s['added']else 'Remove '+tag)
   emit(m,t,tag,s,'two blocks'if status else 'exploratory',seeds,'Science without adaptive Monuments'if k=='monument-isolated'else 'shared live'if m['profile'].endswith('whole')else 'Science live',status=status,options=d['args'])
 else:
  key=k.split('-')[0];a=get(p/'results.json')
  assert digest(p/'results.json')==m['proof'] and digest(p/'proof.json')==a['proof_hash'] and digest(p/'genome.txt')==m['baseline']
  emit(m,titles[key],'',a,'code check',[f['start']],'original code',prs[key],options=f['options'])
assert sum(r['pairs']for r in out)==index['totals']['paired_comparisons']
assert len(out)==sum(x['arms']for x in index['results'])
for r in out:
 for k,v in list(r.items()):
  if isinstance(v,float):r[k]=round(v,8)
with (LAB/'comparisons.csv').open('w',newline='')as d:
 w=csv.DictWriter(d,fieldnames=list(out[0]));w.writeheader();w.writerows(out)
(LAB/'comparisons.json').write_text(json.dumps(out,indent=1)+'\n')
for r in out:
 if r['category']=='two blocks' or abs(r['exact_p'])<.05:
  print(r['run'],r['experiment'],r['pairs'],'%+.2f [%+.2f,%+.2f] p=%.4f'%(r['delta_pp'],r['lower95_pp'],r['upper95_pp'],r['exact_p']))
print(len(out),'comparisons')
