from pathlib import Path
from statistics import median, mean, fmean, stdev
from collections import defaultdict,Counter
import os,math,json,sys
import victory_gene_recovery as comp
d=Path(os.environ['D'])
def table(stage,lane):
 return {p.stem:comp.read(p)for p in sorted((d/stage/lane).glob('*.jsonl')) if p.stat().st_size>0}
def common(x,y):
 seeds=sorted(x.keys()&y.keys())
 return tuple({s:q[s]for s in seeds}for q in[x,y])
def same(x,y):
 def strip(r):
  return {k:v for k,v in r.items()if k not in ('arm','secs')}
 return sum(strip(x[k])==strip(y[k])for k in x)
def p(x,y):
 return comp.compare(x,y)
def stat(vals):
 n=len(vals)
 if not n:return '-'
 m=fmean(vals)
 if len(vals)<2:return f'{m:+.1f}'
 se=stdev(vals)/math.sqrt(n)
 return f'{m:+.1f}±{1.96*se:.1f}'
def report(stage,l,full=False):
 arm=table(stage,l)
 base='pre' if stage in ('history','equivalence')else 'base'
 print(stage,l,' '.join(t+'='+str(len(q))for t,q in arm.items()))
 if base not in arm:return
 for a,b in ([(base,k)for k in arm if k!=base]+([('middle','post')]if stage=='history'and 'middle'in arm and 'post'in arm else [])):
  x,y=common(arm[a],arm[b])
  if not x:continue
  keys=['science_100','techs_150','landing_capped'] if l=='science'else ['theaters_100','culture_100','faith_150','percent_150','tourist_pct_at_decision']
  if stage.startswith('early'):
   keys=['cities','pop','production']+(['campuses','techs','science']if l=='science'else['theaters','culture','faith','tourism'])
   def gap(seed,k,turn='125'):
    try:
     pair=[r[seed]['marks'][turn][r[seed]['seat']] for r in [x,y]]
     if all(m['alive']for m in pair):return pair[1][k]-pair[0][k]
    except KeyError:pass
   print(b,len(x),same(x,y),'same',*(f'{k}={stat([v for s in x if (v:=gap(s,k))!=None])}'for k in keys))
   continue
  o=p(x,y)
  w=o['outcomes']['won_'+l];metrics=o['metrics']
  print(a,b,o['n'],same(x,y),'same',f"win {w['base']}->{w['trial']} +{w['gained']}-{w['lost']} p={w['exact_p']:.4g}",*[f"{k}={c['delta']:+.1f}±{(c['ci95'][1]-c['delta']):.1f}" for k in keys if (c:=metrics.get(k)) and c.get('ci95')])
  if full:print('  ',[(k,v['base'],v['trial'])for k,v in o['outcomes'].items()])
if __name__=='__main__':
 for stage in sys.argv[1:]:
  for l in ['science','culture']: report(stage,l,os.getenv('FULL')=='1')
