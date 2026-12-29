import json,statistics as st,collections as C,os,pathlib
l=pathlib.Path(os.environ['LAB']);result=[]
techs=json.load(open('data/techs.json'));civics=json.load(open('data/civics.json'))
for co in json.load(open(l/'cohort.json')):
 r=co['game']['row'];p=l/'turns'/(r['tag']+'.json')
 if not p.exists():continue
 v=json.load(p.open());turns=[f for k,b in v.items() for f in b]
 tags=co['summary']['genome_treatments']['treatments']
 for node in ['apprenticeship','feudalism','currency','horseback_riding','machinery','industrialization','education','printing','chemistry','rocketry','recorded_history','the_enlightenment','political_philosophy','craftsmanship','early_empire']:
  def first(test):return next((a['turn'] for a in turns if test(a)),None)
  kinds='techs' if node in techs else 'civics';spec=(techs if node in techs else civics)[node]
  seen=first(lambda a:node in a[kinds])
  boosted=first(lambda a:node in a['boosted_'+kinds])
  selected=first(lambda a:a['research']=='TECH_'+node.upper()) if kinds=='techs' else None
  path=first(lambda a:all(z in a[kinds] or a['research']=='TECH_'+z.upper() for z in spec.get('requires',[])))
  unlock=first(lambda a:set(spec.get('requires',[]))<=set(a[kinds]))
  decision=[b[0] for b in v.values() if (path or 999)<=b[0]['turn']<min(seen or 999,boosted or 999)]
  def available(a):return sum(max(0,c[1] or 0) for c in a['builders'])
  result.append(dict(tag=r['tag'],target=r['target'],tech=node,path=path,unlock=unlock,selected=selected,boost=boosted,end=seen,eligible=len(decision),charged=sum(available(a)>0 for a in decision),three=sum(available(a)>=3 for a in decision),peak=max((available(a) for a in decision),default=0),science_road='science-road-builds-its-eurekas' in tags,park='research-parks-at-boost-line' in tags))
(l/'boost-timing.json').write_text(json.dumps(result,indent=1))
for node in sorted(set(r['tech'] for r in result)):
 a=[r for r in result if r['tech']==node and r['end']];s=[r for r in a if r['target']=='science']
 def fmt(z):return f"{sum(bool(r['boost']) for r in z)}/{len(z)}"
 print(node,fmt(s),fmt(a))
for r in result:
 if r['target']=='science' and r['tech']=='apprenticeship':
  print(r['tag'][-10:],*(r[k] if r[k]!=None else '-' for k in ['path','unlock','selected','boost','end','eligible','charged','three','peak','science_road','park']))
