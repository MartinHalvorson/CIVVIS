from pairs import LAB
import json,gzip,collections as C,statistics as S,hashlib,random,runpy,sys
z=runpy.run_path(str(LAB/'plot-report.py'))
def cluster(t):
 p=LAB/'plots-source'/(t+'.gz')
 if not p.exists():p=next((LAB/'history-replay').glob('*--'+t+'.gz'))
 a=[]
 for l in gzip.open(p):
  v=json.loads(l)
  if v['kind']=='tiles':
   assert v['width']==74,(p.name,v['width'])
   a.extend((w['x'],w['y'],w['t'],w.get('f'),w.get('r'))for w in v['plots'])
  if v['kind']=='state'and a:break
 assert a
 return hashlib.sha256(json.dumps(sorted(set(a),key=str)).encode()).hexdigest()
def ratio(g):
 a0,a1,b0,b1=g
 if not a0 or not b0:return None
 return 100*(a1/a0-b1/b0)
def assess(rows,groups):
 s={t:[0]*4 for t in groups.values()}
 for a in rows:
  p=s[groups[a['tag']]];idx=0 if a['same']else 2;p[idx]+=1;p[idx+1]+=not a['worked']
 def totals(d):return [sum(l)for l in zip(*d)]
 b=list(s.values());v=totals(b);seed=random.Random(463983)
 values=[r for _ in range(10000)if(r:=ratio(totals(seed.choices(b,k=len(b)))))!=None]
 return dict(counts=v,delta=round(ratio(v),1) if ratio(v)!=None else None,ci95=[round(q,1)for q in S.quantiles(values,n=40)[::38]] if len(values)>10 else None,n=len(values))
for src in sys.argv[1:]:
 data=json.loads((LAB/('plots-'+src+'.json')).read_text());groups={q['tag']:cluster(q['tag']) for q in data};assert len(groups)==len(data);print(src,len(data),len(set(groups.values())),'starts')
 f=[a for a in z['rows'](src) if a['kind'] in ('plain12','plain13','plain22')]
 tot=sum(a['order']=='buy_plot' and a['t']<75 for r in data for a in r['events']);print(tot,'receipts earlier than T75',len(list(z['rows'](src))),'matched',len(f),'plain')
 report=dict(clusters=groups,receipt_count=tot)
 for label,q in [('pooled',f),('one',[a for a in f if a['same']<=1]),('two',[a for a in f if a['same']!=1]),('two-prod',[a for a in f if a['kind']!='plain13']),('12',[a for a in f if a['kind']=='plain12']),('22',[a for a in f if a['kind']=='plain22'])]:
  report[label]=assess(q,groups);print(label,report[label])
 (LAB/('plot-stats-'+src+'.json')).write_text(json.dumps(report,indent=1)+'\n')
