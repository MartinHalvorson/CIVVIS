from pairs import LAB,summary
import sys,math,json,statistics as stat
def numbers(v):
 y=summary(v);return f"{y['n']} {y['mean']:+.2f} ±{y['se']:.2f}" if len(v)>1 else str(v)
def read(path):return json.loads(path.read_text())
def series(path):return {g['seed']:g for g in map(json.loads,path.open()) if g['kind']=='game'}
def study(label):
 root=LAB/label;r=read(root/'results.json');proof=read(root/'proof.json');eq={k['seed'] for k in proof if not k['changes'] and k['journals_equal']};blocks=[];totals=[]
 for i in range(0,r['n'],16):
  a,b=[series(root/f'{q}-{i:03}.jsonl') for q in ('base','test')];assert len(a)==len(b)==16 and a.keys()==b.keys()
  ordered=sorted(a.keys())
  h=[]
  for k in ordered:
   x,y=a[k],b[k];h.append(dict(seed=k,equal=k in eq,base=x['cpu_secs']/x['turn'],test=y['cpu_secs']/y['turn'],**{f:100*math.log(y[f]*x['turn']/(x[f]*y['turn'])) for f in ('cpu_secs','secs')}))
  blocks.append(h);totals.extend(h)
 print(label,'pairs',len(totals),'equal',len(eq))
 for key in ['cpu_secs','secs']:
  vals=[[u[key] for u in h if u['equal']] for h in blocks];m=[stat.fmean(h) for h in vals if h]
  print(key,'all',numbers([t[key] for t in totals]),'equal',numbers([v for h in vals for v in h]),'block',numbers(m),'by block',','.join(f"{v:+.1f}" for v in m),'base first',numbers(m[0::2]),'test first',numbers(m[1::2]))
 assert abs(r['log_cpu_secs_per_turn_pct']['mean']-stat.fmean(t['cpu_secs'] for t in totals))<1e-8
 (root/'timing.json').write_text(json.dumps(dict(data=blocks),indent=1)+'\n')
for n in sys.argv[1:]:study(n)
