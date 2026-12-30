from compare import *
changed_games=0;frames=0
cohorts=['.','holdout','fresh']
out=[]
for d in cohorts:
 folder=Path(d)
 sample=json.load(open(folder/'cases.json'))
 report=json.load(open(folder/'safe-comparison.json'))
 for tag in sorted({x['tag']for x in report['records']}):
  case=next(q for q in sample if q['tag']==tag)
  changed_games+=1
  for b,lab in [('before','plain'),('chosen','safe')]:
   plain=run(b,'noexplain-'+b,case,99,explain=False)
   expected=load(folder/lab,case)
   assert plain==expected
   if b=='before':frames+=len(plain)
  print(tag,len(plain),flush=True)
 for tag,i,t,f,o,n in report['changed']:
  case=next(q for q in sample if q['tag']==tag)
  a,b=[load(folder/lab,case)[i]for lab in ('plain','safe')]
  assert a[:3]==b[:3]==[i,t,f]
  assert all(x.get('verb')=='TRADE_ROUTE' for x in a[-1] if x not in b[-1]),(tag,t)
  assert all(x.get('verb')=='TRADE_ROUTE' for x in b[-1] if x not in a[-1]),(tag,t)
  out.append(dict(tag=tag,cohort=d,t=t,f=f,i=i,old=o,new=n))
print('checked',changed_games,frames,len(out))
json.dump(out,open('routes-changed.json','w'),indent=1)
