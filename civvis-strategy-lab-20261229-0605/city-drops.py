import json,os,pathlib,collections as C
l=pathlib.Path(os.environ['LAB']);drops=[];n=0
for co in json.load(open(l/'cohort.json')):
 r=co['game']['row'];tag=r['tag'];p=l/'turns'/(tag+'.json')
 if not p.exists():continue
 n+=1;a=[q[0] for q in json.load(p.open()).values()]
 for v,w in zip(a,a[1:]):
  if v['turn']+1!=w['turn']:continue
  for c in v['cities']:
   if any(c['x']==j['x'] and c['y']==j['y'] for j in w['cities']):continue
   drops.append(dict(tag=tag,lane=r['target'],outcome=r['victory'],turn=v['turn'],next=w['turn'],name=c['name'],pos=[c['x'],c['y']],pop=c['pop'],loyalty=c['loyalty'],walls='walls' in c['buildings'],capital=c['capital'],head=c['producing'],hostiles=v['hostiles'],end=r['turns']))
print(n,'games',len(set(r['tag'] for r in drops)),'with disappeared cities',len(drops),'transitions',C.Counter(r['lane'] for r in drops),C.Counter(r['walls'] for r in drops))
print('prior to t100',sum(r['next']<=100 for r in drops),'low loyalty',sum(r['loyalty']<=20 for r in drops),'near hostiles',sum(bool(r['hostiles']) for r in drops))
(l/'city-drops.json').write_text(json.dumps(drops,indent=1))
