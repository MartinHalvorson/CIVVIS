"""Turn the sealed contrasts into the selected public tables and the full private report."""
from pairs import LAB,digest
from pathlib import Path
import os,sys,json,csv,math,re
def read(f):return json.loads((LAB/f).read_text())
def get(f):return (LAB/(f+'.md')).read_text().strip()
rows=list(csv.DictReader((LAB/'comparisons.csv').open()))
def select(run,rule=None):
 a=[q for q in rows if q['run']==run and (rule is None or q['rule']==rule)]
 if not a:return None
 r,=a;assert all(r[f]for f in ['pairs','base_wins','test_wins','lower95_pp','upper95_pp'])
 return r
def num(r,k):return float(r[k])
def effect(r,k,se):return f"{num(r,k):+.2f} ± {num(r,se):.2f}".replace('-','−')
def article_table():
 a=['| Change | Profile | First seed | Wins / pairs | Gains / losses | Change (pp ± SE) | 95% interval (pp) |','|---|---|---:|---:|---:|---:|---:|']
 def show(name,label,tag=None):
  r=select(name,tag)
  if not r:return
  assert r['category']=='two blocks'
  profile='Mixed' if r['profile'].endswith('-whole')else'Science'
  start,end=map(int,r['start_seeds'].split());assert end-start==100000
  wins=f"{r['base_wins']} → {r['test_wins']} / {r['pairs']}"
  interval=f"{num(r,'lower95_pp'):+.2f} to {num(r,'upper95_pp'):+.2f}".replace('-','−')
  a.append(f"| {label} | {profile} | {start} | {wins} | {r['gained']} / {r['lost']} | {effect(r,'delta_pp','se_pp')} | {interval} |")
 for name,label in [('feud','Earlier Feudalism'),('iz','Drop Industrial Zone priority'),('spy','Earlier Spies'),('armed','Drop armed opening')]:
  for variant in ['whole','science']:show(name+'-'+variant,label)
  if name=='iz':show('iz-check','Repeat on fresh starts')
  if name=='spy':show('monument-isolated','Drop both Monument triggers')
 for label,tag in [('Drop Trader purchase','gold-buys-the-idle-trader'),('Drop Trader queue claim','trader-fills-the-idle-route')]:show('trade-check',label,tag)
 return '\n'.join(a)
if __name__=='__main__':
 text=get('eval-draft').replace('{{TABLE}}',article_table())
 for tag in ['DEFENCE','COMBINED','DECISION']:
  fn=LAB/f'public-{tag.lower()}.md'
  if fn.exists():text=text.replace('{{'+tag+'}}',fn.read_text().strip())
 if 'finish'in sys.argv:
  assert '{{'not in text
  assert all(select(name) for name in ['armed-whole','armed-science'])
  assert select('trade-check','gold-buys-the-idle-trader') and select('trade-check','trader-fills-the-idle-route')
 (LAB/'public.md').write_text(text.strip()+'\n')
 print(len(text.split()),'words',text.count('| Mixed |'),text.count('| Science |'),re.findall(r'{{[A-Z]+}}',text))
