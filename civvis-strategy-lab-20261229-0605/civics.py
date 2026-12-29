"""Measure first choices from the same observer on every saved journal."""
import os,json,statistics as st,pathlib,re,sys,collections as C
from pairs import summary,LAB
def firsts(root):
 result={}
 for p in root.glob('arm*.journal.*.txt'):
  seed=int(p.stem.split('.')[-1])
  choices={};log=p.read_text();tag='base' if p.name.startswith('arm_baseline') else 'test'
  for t,mark in re.findall(r'^t(\d+) p\d+ Research Adopting the ([a-z ]+) civic \|',log,re.M):choices.setdefault(mark,int(t))
  for pat,mark in [(r'Government Changing government to (?:monarchy|theocracy|merchant republic)','gov2'),(r'Policies Slotted serfdom ','serfdom'),(r'Policies Slotted natural philosophy ','natural philosophy'),(r'Research Researching education ','education'),(r'Research Researching industrialization ','industrialization'),(r'Research Researching rocketry ','rocketry')]:
   m=re.search(r'^t(\d+) p\d+ '+pat,log,re.M)
   if m:choices[mark]=int(m.group(1))
  result.setdefault(seed,{})[tag]=choices
 return result
def analyze(n):
 d=firsts(LAB/n);out={}
 both=[(v['base'],v['test']) for v in d.values() if 'base' in v and 'test' in v]
 for key in ['defensive tactics','feudalism','divine right','gov2','serfdom','natural philosophy','education','industrialization','rocketry']:
  pairs=[(x[key],y[key]) for x,y in both if key in x and key in y]
  if not pairs:continue
  r=summary([y-x for x,y in pairs]);r.update(before=st.median(x for x,y in pairs),after=st.median(y for x,y in pairs),missing_base=sum(key not in x for x,y in both),missing_test=sum(key not in y for x,y in both),earlier=sum(y<x for x,y in pairs),later=sum(y>x for x,y in pairs))
  print(key,'n',r['n'],'median',r['before'],'to',r['after'],'median delta',r['median'],'earlier/later',r['earlier'],r['later'])
  out[key]=r
 (LAB/(n+'.timing.json')).write_text(json.dumps(dict(data=d,by_milestone=out),indent=2)+'\n')
if __name__=='__main__':
 for n in sys.argv[1:]:analyze(n)
