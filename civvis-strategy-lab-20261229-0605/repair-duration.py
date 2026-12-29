"""Post hoc sensitivity. Count observed turns in service, with strict pair-wise follow-up."""
from pairs import LAB,summary,digest
import json,collections as C
def read(path):return json.loads(path.read_text())
def frame(label,seed,arm):
 d=LAB/'measured-boards'/label/f'{seed}-{arm}';s=read(d/'result.json');p=d/f'{seed}-{s["seat"]}.jsonl';assert s['board']==digest(p)
 return {j['turn']:j for j in map(json.loads,p.open())}
def score(frames,t,pos,name):
 a=[]
 for h in range(1,21):
  if t+h not in frames:break
  got=[not bad for city in frames[t+h]['cities'] for tile,kind,bad,res in city['improved'] if tile==pos and res==name]
  if len(got)!=1:break
  a+=got
 return ''.join(str(int(k))for k in a)
allcases=[]
for label in ['repair-whole','repair-science','repair-unassisted']:
 for extra in ['','-extra']:
  for o in read(LAB/(label+extra+'-waits.json'))['sample']:
   if o['why']!='observed': continue
   seed=o['seed'];t=o['t'];v=[score(frame(label,seed,a),t,o['point'],o['resource']) for a in ['base','test']]
   if v[0][:min(map(len,v))]!=v[1][:min(map(len,v))]:print(seed,t,o['resource'],*v)
   allcases.append(dict(label=label,seed=seed,t=t,rec=v,resource=o['resource'],extra=bool(extra)))
for h in [3,5,10,15,20]:
 good=[(q['rec'][0][:h].count('1'),q['rec'][1][:h].count('1')) for q in allcases if min(map(len,q['rec']))>=h]
 print(h,len(good),sum(a for a,b in good),sum(b for a,b in good),summary([b-a for a,b in good]))
(LAB/'repair-uptime.json').write_text(json.dumps(allcases,indent=1)+'\n')
